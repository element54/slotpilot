//! The USB box over USB, through `nusb` (pure Rust: usbfs on Linux, IOKit
//! on macOS, WinUSB on Windows).

use std::io::{self, ErrorKind};
use std::time::Duration;

use nusb::transfer::{Buffer, In, Interrupt, Out, TransferError};
use nusb::{Endpoint, MaybeFuture};

use super::Transport;
use super::protocol::{ENDPOINT_IN, ENDPOINT_OUT, MAX_PACKET, PRODUCT_ID, VENDOR_ID};

/// The interface that holds the box's interrupt endpoints.
const INTERFACE: u8 = 0;

/// How long to wait for an answer that a transfer cut off left behind:
/// two of the box's interrupt polls, 32 ms apart.
const DRAIN_WAIT: Duration = Duration::from_millis(70);

/// A box found on the USB bus, not yet opened.
#[derive(Debug, Clone)]
pub struct Found {
    info: nusb::DeviceInfo,
}

impl Found {
    /// Where the box is plugged in, e.g. for a log message.
    pub fn location(&self) -> String {
        let ports: Vec<String> = self.info.port_chain().iter().map(u8::to_string).collect();
        format!("{}-{}", self.info.bus_id(), ports.join("."))
    }

    /// Opens the box for exclusive use.
    pub fn open(&self, timeout: Duration) -> io::Result<UsbTransport> {
        let device = self.info.open().wait()?;
        let interface = device.detach_and_claim_interface(INTERFACE).wait()?;
        Ok(UsbTransport {
            out: interface.endpoint::<Interrupt, Out>(ENDPOINT_OUT)?,
            input: interface.endpoint::<Interrupt, In>(ENDPOINT_IN)?,
            timeout,
        })
    }
}

/// Every USB box plugged in.
pub fn find() -> io::Result<Vec<Found>> {
    Ok(nusb::list_devices()
        .wait()?
        .filter(|info| info.vendor_id() == VENDOR_ID && info.product_id() == PRODUCT_ID)
        .map(|info| Found { info })
        .collect())
}

/// An opened box: one request on the interrupt OUT endpoint, then one
/// answer from the interrupt IN endpoint. The box polls them every 32 ms,
/// so one exchange may take that long twice.
pub struct UsbTransport {
    out: Endpoint<Interrupt, Out>,
    input: Endpoint<Interrupt, In>,
    timeout: Duration,
}

impl Transport for UsbTransport {
    fn transfer(&mut self, request: &[u8]) -> io::Result<Vec<u8>> {
        self.out
            .transfer_blocking(Buffer::from(request.to_vec()), self.timeout)
            .into_result()
            .map_err(transfer_error)?;
        // An IN transfer asks for whole packets.
        let packet = self.input.max_packet_size().max(1);
        let buffer = Buffer::new(MAX_PACKET.div_ceil(packet) * packet);
        let answer = self
            .input
            .transfer_blocking(buffer, self.timeout)
            .into_result()
            .map_err(transfer_error)?;
        Ok(answer.to_vec())
    }

    fn drain(&mut self) -> usize {
        let packet = self.input.max_packet_size().max(1);
        let mut dropped = 0;
        // An answer left waits for the box's next interrupt poll.
        for _ in 0..4 {
            let buffer = Buffer::new(MAX_PACKET.div_ceil(packet) * packet);
            match self
                .input
                .transfer_blocking(buffer, DRAIN_WAIT)
                .into_result()
            {
                Ok(answer) if !answer.is_empty() => dropped += answer.len(),
                _ => break,
            }
        }
        dropped
    }
}

/// A transfer cut off by the timeout counts as a timeout, as an unanswered
/// request does on the serial controller.
fn transfer_error(error: TransferError) -> io::Error {
    match error {
        TransferError::Cancelled => ErrorKind::TimedOut.into(),
        other => other.into(),
    }
}
