//! Watching the bytes between the service and the controller, e.g. to show
//! them while testing a connection.

use std::io::{self, Read, Write};

/// Bytes that went over the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Traffic {
    /// Written to the controller.
    Sent(Vec<u8>),
    /// Read from the controller, as they arrived.
    Received(Vec<u8>),
}

/// A byte stream that hands a copy of every byte read or written to a
/// sink, and is otherwise the stream it wraps.
pub struct Tap<P> {
    inner: P,
    sink: Box<dyn FnMut(Traffic) + Send>,
}

impl<P> Tap<P> {
    /// Hands one transfer's request and answer to the sink, for transports
    /// that are not byte streams.
    pub fn exchange(
        &mut self,
        request: &[u8],
        exchange: impl FnOnce(&mut P, &[u8]) -> io::Result<Vec<u8>>,
    ) -> io::Result<Vec<u8>> {
        (self.sink)(Traffic::Sent(request.to_vec()));
        let answer = exchange(&mut self.inner, request)?;
        (self.sink)(Traffic::Received(answer.clone()));
        Ok(answer)
    }

    pub fn new(inner: P, sink: impl FnMut(Traffic) + Send + 'static) -> Tap<P> {
        Tap {
            inner,
            sink: Box::new(sink),
        }
    }

    /// The stream itself, e.g. to change a serial port's speed.
    pub fn get_mut(&mut self) -> &mut P {
        &mut self.inner
    }
}

impl<P: Read> Read for Tap<P> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buffer)?;
        if n > 0 {
            (self.sink)(Traffic::Received(buffer[..n].to_vec()));
        }
        Ok(n)
    }
}

impl<P: Write> Write for Tap<P> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(bytes)?;
        if n > 0 {
            (self.sink)(Traffic::Sent(bytes[..n].to_vec()));
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
