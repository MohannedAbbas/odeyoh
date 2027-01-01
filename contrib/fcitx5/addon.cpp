// SPDX-License-Identifier: MIT OR Apache-2.0
//
// Fcitx5 addon half of odeyoh's Fcitx5 text delivery backend.
//
// It connects to $XDG_RUNTIME_DIR/odeyoh/fcitx5.sock and commits text from the
// odeyoh daemon into the currently focused Fcitx5 input context. The wire
// protocol is shared with odeyoh-fcitx/src/protocol.rs:
//   frame = u32 le length (tag + payload), tag byte, payload bytes
//   addon -> daemon: 'H' + u32 le protocol version (1)
//   daemon -> addon: 'C' + UTF-8 text
//   addon -> daemon: 'K' + status byte (0 committed, 1 no focus, 2 secure)

#include <cerrno>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <string>
#include <string_view>

#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

#include <fcitx-utils/capabilityflags.h>
#include <fcitx-utils/event.h>
#include <fcitx/addonfactory.h>
#include <fcitx/addoninstance.h>
#include <fcitx/addonmanager.h>
#include <fcitx/inputcontext.h>
#include <fcitx/instance.h>

namespace {

constexpr uint32_t kProtocolVersion = 1;
constexpr char kTagHello = 'H';
constexpr char kTagCommit = 'C';
constexpr char kTagReply = 'K';
constexpr uint8_t kStatusOk = 0;
constexpr uint8_t kStatusNoFocus = 1;
constexpr uint8_t kStatusSecure = 2;
constexpr size_t kMaxFrame = 1 << 20;
constexpr uint64_t kRetryUsec = 250000;

void append_u32(std::string &out, uint32_t value) {
    out.push_back(static_cast<char>(value & 0xff));
    out.push_back(static_cast<char>((value >> 8) & 0xff));
    out.push_back(static_cast<char>((value >> 16) & 0xff));
    out.push_back(static_cast<char>((value >> 24) & 0xff));
}

uint32_t read_u32(const char *data) {
    const auto *bytes = reinterpret_cast<const unsigned char *>(data);
    return static_cast<uint32_t>(bytes[0]) |
           (static_cast<uint32_t>(bytes[1]) << 8) |
           (static_cast<uint32_t>(bytes[2]) << 16) |
           (static_cast<uint32_t>(bytes[3]) << 24);
}

class OdeyohAddon final : public fcitx::AddonInstance {
public:
    explicit OdeyohAddon(fcitx::Instance *instance) : instance_(instance) {
        connect_socket();
        retry_ = instance_->eventLoop().addTimeEvent(
            CLOCK_MONOTONIC, fcitx::now(CLOCK_MONOTONIC) + kRetryUsec, 0,
            [this](fcitx::EventSourceTime *source, uint64_t) {
                if (fd_ < 0) {
                    connect_socket();
                }
                source->setNextInterval(kRetryUsec);
                return true;
            });
        retry_->setEnabled(true);
    }

    ~OdeyohAddon() override {
        retry_.reset();
        disconnect();
    }

private:
    static std::string socket_path() {
        const char *runtime = std::getenv("XDG_RUNTIME_DIR");
        std::string base = (runtime != nullptr && runtime[0] != '\0')
                               ? std::string(runtime)
                               : std::string("/tmp");
        return base + "/odeyoh/fcitx5.sock";
    }

    bool connect_socket() {
        if (fd_ >= 0) {
            return true;
        }
        const std::string path = socket_path();
        sockaddr_un address{};
        address.sun_family = AF_UNIX;
        if (path.size() >= sizeof(address.sun_path)) {
            return false;
        }
        std::memcpy(address.sun_path, path.c_str(), path.size() + 1);

        int fd = ::socket(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if (fd < 0) {
            return false;
        }
        if (::connect(fd, reinterpret_cast<sockaddr *>(&address),
                      sizeof(address)) != 0) {
            ::close(fd);
            return false;
        }
        const int flags = ::fcntl(fd, F_GETFL, 0);
        if (flags >= 0) {
            ::fcntl(fd, F_SETFL, flags | O_NONBLOCK);
        }
        fd_ = fd;
        io_ = instance_->eventLoop().addIOEvent(
            fd_, fcitx::IOEventFlag::In,
            [this](fcitx::EventSourceIO *, int, fcitx::IOEventFlags) {
                read_available();
                return true;
            });

        std::string hello;
        append_u32(hello, kProtocolVersion);
        if (!send_frame(kTagHello, hello)) {
            return false;
        }
        return fd_ >= 0;
    }

    void disconnect() {
        io_.reset();
        if (fd_ >= 0) {
            ::close(fd_);
            fd_ = -1;
        }
        input_.clear();
    }

    bool send_frame(char tag, std::string_view payload) {
        if (fd_ < 0) {
            return false;
        }
        std::string frame;
        append_u32(frame, static_cast<uint32_t>(payload.size() + 1));
        frame.push_back(tag);
        frame.append(payload.data(), payload.size());

        size_t sent = 0;
        while (sent < frame.size()) {
            const ssize_t n = ::send(fd_, frame.data() + sent, frame.size() - sent,
                                     MSG_NOSIGNAL);
            if (n < 0) {
                if (errno == EINTR) {
                    continue;
                }
                disconnect();
                return false;
            }
            if (n == 0) {
                disconnect();
                return false;
            }
            sent += static_cast<size_t>(n);
        }
        return true;
    }

    void read_available() {
        char buffer[4096];
        while (fd_ >= 0) {
            const ssize_t n = ::recv(fd_, buffer, sizeof(buffer), 0);
            if (n < 0) {
                if (errno == EAGAIN || errno == EWOULDBLOCK) {
                    return;
                }
                if (errno == EINTR) {
                    continue;
                }
                disconnect();
                return;
            }
            if (n == 0) {
                disconnect();
                return;
            }
            input_.append(buffer, static_cast<size_t>(n));
            if (!parse_frames()) {
                disconnect();
                return;
            }
        }
    }

    bool parse_frames() {
        while (input_.size() >= 4) {
            const uint32_t length = read_u32(input_.data());
            if (length == 0 || length > kMaxFrame) {
                return false;
            }
            if (input_.size() < 4 + length) {
                return true;
            }
            const char tag = input_[4];
            const std::string payload = input_.substr(5, length - 1);
            input_.erase(0, 4 + length);
            if (!handle_frame(tag, payload)) {
                return false;
            }
        }
        return true;
    }

    bool handle_frame(char tag, const std::string &payload) {
        if (tag != kTagCommit) {
            return false;
        }
        uint8_t status = kStatusOk;
        auto *ic = instance_->lastFocusedInputContext();
        if (ic == nullptr || !ic->hasFocus()) {
            status = kStatusNoFocus;
        } else if (ic->capabilityFlags().testAny(
                       fcitx::CapabilityFlag::PasswordOrSensitive)) {
            status = kStatusSecure;
        } else {
            ic->commitString(payload);
        }
        const char byte = static_cast<char>(status);
        return send_frame(kTagReply, std::string_view(&byte, 1));
    }

    fcitx::Instance *instance_;
    int fd_ = -1;
    std::unique_ptr<fcitx::EventSourceIO> io_;
    std::unique_ptr<fcitx::EventSourceTime> retry_;
    std::string input_;
};

class OdeyohFactory final : public fcitx::AddonFactory {
public:
    fcitx::AddonInstance *create(fcitx::AddonManager *manager) override {
        return new OdeyohAddon(manager->instance());
    }
};

} // namespace

FCITX_ADDON_FACTORY(OdeyohFactory)
