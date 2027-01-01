use std::io::{self, Write};

use odeyoh_core::TextSink;
use odeyoh_input::{StdoutSink, WriterSink, stdout};

#[test]
fn writer_sink_writes_text_and_a_trailing_newline() {
    let mut sink = WriterSink::new(Vec::<u8>::new());
    sink.deliver("hola mundo").unwrap();
    assert_eq!(sink.into_inner(), b"hola mundo\n");
}

#[test]
fn writer_sink_can_omit_the_trailing_newline() {
    let mut sink = WriterSink::without_newline(Vec::<u8>::new());
    sink.deliver("hola").unwrap();
    sink.deliver(" mundo").unwrap();
    assert_eq!(sink.into_inner(), b"hola mundo");
}

#[test]
fn writer_sink_preserves_unicode_and_internal_newlines() {
    let mut sink = WriterSink::new(Vec::<u8>::new());
    sink.deliver("¿Dónde está el niño?\n¡Muy bien!").unwrap();
    assert_eq!(
        String::from_utf8(sink.into_inner()).unwrap(),
        "¿Dónde está el niño?\n¡Muy bien!\n"
    );
}

#[test]
fn writer_sink_maps_io_errors_to_sink_errors() {
    struct FailingWriter;

    impl Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut sink = WriterSink::new(FailingWriter);
    let error = sink.deliver("hola").unwrap_err();
    assert!(error.to_string().contains("pipe closed"), "{error}");
}

#[test]
fn writer_sink_is_object_safe_as_a_text_sink() {
    let mut sink: Box<dyn TextSink> = Box::new(WriterSink::new(Vec::<u8>::new()));
    sink.deliver("hello").unwrap();
}

#[test]
fn stdout_constructors_have_the_expected_types() {
    fn assert_stdout_sink(_: StdoutSink) {}
    assert_stdout_sink(stdout());
}
