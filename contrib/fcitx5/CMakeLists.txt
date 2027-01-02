cmake_minimum_required(VERSION 3.16)
set(ODEYOH_FCITX5_VERSION "0.3.0" CACHE STRING "odeyoh workspace version")
project(odeyoh-fcitx5 VERSION ${ODEYOH_FCITX5_VERSION} LANGUAGES CXX)

include(GNUInstallDirs)
find_package(Fcitx5Core REQUIRED)

add_library(odeyoh-fcitx5 MODULE addon.cpp)
target_compile_features(odeyoh-fcitx5 PRIVATE cxx_std_20)
target_compile_options(odeyoh-fcitx5 PRIVATE -Wall -Wextra -Werror)
target_link_libraries(odeyoh-fcitx5 PRIVATE Fcitx5::Core)
set_target_properties(
  odeyoh-fcitx5
  PROPERTIES
    OUTPUT_NAME odeyoh
    CXX_VISIBILITY_PRESET hidden
)

configure_file(odeyoh.conf.in odeyoh.conf @ONLY)

install(TARGETS odeyoh-fcitx5 DESTINATION "${FCITX_INSTALL_ADDONDIR}")
install(FILES "${CMAKE_CURRENT_BINARY_DIR}/odeyoh.conf"
        DESTINATION "${FCITX_INSTALL_PKGDATADIR}/addon")
