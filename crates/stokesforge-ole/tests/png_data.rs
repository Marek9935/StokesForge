//! The graph data of a PNG, against the format owner (`stokesforge-persistence`, #576).

use stokesforge_ole::png_data::{base64_decode, base64_encode, embed_png};
use stokesforge_persistence::graph_payload;

const FIGURE: &[u8] =
    include_bytes!("../../stokesforge-persistence/tests/witnesses/graph-payload-v1/figure.png");

#[test]
fn base64_is_the_one_of_the_format() {
    for len in 0..40usize {
        let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
        assert_eq!(base64_encode(&bytes), graph_payload::base64_encode(&bytes));
        assert_eq!(base64_decode(base64_encode(&bytes).as_bytes()), Some(bytes));
    }
}

#[test]
fn base64_refuses_what_is_not_padded_standard_text() {
    for bad in ["abc", "ab=c", "====", "a b=", "ab==cd==", "a!cd"] {
        assert_eq!(base64_decode(bad.as_bytes()), None, "{bad}");
    }
}

#[test]
fn a_png_with_data_is_written_as_the_format_owner_writes_it() {
    let envelope = graph_payload::extract(FIGURE).unwrap().unwrap();
    // The witness already carries it: embedding again changes nothing, byte for byte.
    assert_eq!(embed_png(FIGURE, &envelope).unwrap(), FIGURE);
}

#[test]
fn another_envelope_replaces_the_one_in_the_picture_and_is_read_back() {
    let other = b"SFGP\x01\x00\x00\x00 some other project".to_vec();
    let png = embed_png(FIGURE, &other).unwrap();
    assert_eq!(graph_payload::extract(&png).unwrap(), Some(other.clone()));
    assert_eq!(png, graph_payload::embed_png(FIGURE, &other).unwrap());
}

#[test]
fn what_is_not_a_png_is_refused() {
    assert_eq!(embed_png(b"<svg/>", b"SFGP"), None);
    assert_eq!(embed_png(&FIGURE[..FIGURE.len() - 20], b"SFGP"), None);
    assert_eq!(embed_png(&FIGURE[..8], b"SFGP"), None);
}
