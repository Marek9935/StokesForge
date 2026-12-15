//! Identity of the object and names of its streams.
//!
//! These values are frozen by invariant 12 (they live in documents for
//! years). They are repeated here from `stokesforge_persistence::ole_object`
//! so that the COM server does not link the whole persistence stack; the test
//! `ids_match_the_persistence_crate` keeps the two copies equal.

/// Class identifier, most significant byte first (the text form).
pub const CLSID: u128 = 0x5A3F_9C10_7B2E_4D18_9E6A_0C5F_2B7D_1E44;
/// Programmatic identifier.
pub const PROG_ID: &str = "StokesForge.Graph.1";
/// Name the suites show for the object.
pub const USER_TYPE: &str = "StokesForge Graph";
/// Stream holding the envelope, opaque here.
pub const NATIVE_STREAM: &str = "Native";
/// Extra stream holding an enhanced metafile: the picture of the graph. Ours
/// only, absent in objects made elsewhere, ignored by every other reader; its
/// version is the fact of being an EMF (`picture::emf_frame`).
pub const PREVIEW_STREAM: &str = "Preview";
/// First bytes of an envelope.
pub const ENVELOPE_MAGIC: &[u8; 4] = b"SFGP";

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_persistence::ole_object as p;

    #[test]
    fn ids_match_the_persistence_crate() {
        assert_eq!(CLSID, p::CLSID);
        assert_eq!(PROG_ID, p::PROG_ID);
        assert_eq!(USER_TYPE, p::USER_TYPE);
        assert_eq!(NATIVE_STREAM, p::NATIVE_STREAM);
        assert_eq!(PREVIEW_STREAM, p::PREVIEW_STREAM);
        // The magic is private there: the writer accepts it and refuses the rest.
        let mut accepted = ENVELOPE_MAGIC.to_vec();
        accepted.extend_from_slice(b"-anything");
        assert!(p::write(&accepted).is_ok());
        assert!(p::write(b"SFGQ-anything").is_err());
    }
}
