//! Version handshake: each side announces its protocol version first, and a
//! mismatch ends the session before anything else is exchanged (an extension
//! written for another protocol must fail loudly, not misread a block).

use std::io::Read;

use crate::frame::{read_message, FrameError};
use crate::message::{ChildMessage, HostMessage};

/// Version of the framed protocol. Bump on any incompatible change of
/// [`crate::frame`] or [`crate::message`].
pub const PROTOCOL: u32 = 1;

/// Checks the version announced by the other side.
pub fn check_protocol(theirs: u32) -> Result<(), FrameError> {
    if theirs == PROTOCOL {
        Ok(())
    } else {
        Err(FrameError::ProtocolMismatch {
            ours: PROTOCOL,
            theirs,
        })
    }
}

/// Reads the child's first message: its tools. The host calls this.
pub fn expect_child_hello<R: Read>(input: &mut R) -> Result<Vec<String>, FrameError> {
    match read_message::<_, ChildMessage>(input)?.0 {
        ChildMessage::Hello { protocol, tools } => {
            check_protocol(protocol)?;
            Ok(tools.unwrap_or_default())
        }
        ChildMessage::Error { kind, message, .. } => {
            Err(FrameError::Malformed(format!("{kind}: {message}")))
        }
        other => Err(FrameError::Malformed(format!(
            "expected hello, got {other:?}"
        ))),
    }
}

/// Reads the host's first message. The child calls this.
pub fn expect_host_hello<R: Read>(input: &mut R) -> Result<(), FrameError> {
    match read_message::<_, HostMessage>(input)?.0 {
        HostMessage::Hello { protocol } => check_protocol(protocol),
        other => Err(FrameError::Malformed(format!(
            "expected hello, got {other:?}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::write_message;

    fn child_hello(protocol: u32) -> Vec<u8> {
        let mut out = Vec::new();
        let hello = ChildMessage::Hello {
            protocol,
            tools: Some(vec!["a".into()]),
        };
        write_message(&mut out, &hello, &[]).unwrap();
        out
    }

    #[test]
    fn a_hello_of_the_next_protocol_is_a_mismatch() {
        let bytes = child_hello(PROTOCOL + 1);
        let err = expect_child_hello(&mut bytes.as_slice()).unwrap_err();
        assert!(matches!(
            err,
            FrameError::ProtocolMismatch { ours, theirs } if ours == PROTOCOL && theirs == PROTOCOL + 1
        ));
        let mut host = Vec::new();
        write_message(
            &mut host,
            &HostMessage::Hello {
                protocol: PROTOCOL + 1,
            },
            &[],
        )
        .unwrap();
        assert!(matches!(
            expect_host_hello(&mut host.as_slice()),
            Err(FrameError::ProtocolMismatch { .. })
        ));
    }

    #[test]
    fn a_matching_hello_gives_the_tools() {
        let bytes = child_hello(PROTOCOL);
        assert_eq!(
            expect_child_hello(&mut bytes.as_slice()).unwrap(),
            vec!["a".to_string()]
        );
    }
}
