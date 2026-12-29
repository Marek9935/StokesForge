//! Graph themes as records (#540): a theme is stored exactly like a graph
//! spec (`PlotSpecRecord`), with its name, its colours-only flag, the parts it
//! sets and its id (#635).
//!
//! Two uses share this codec: the `.stf` (`FileBody::project_themes`) and the
//! user's themes on this machine (#539), which store the bytes of
//! [`encode_themes`] wherever they like. Nothing here touches a file.
//!
//! Reading degrades (invariant 10): a theme whose record does not decode, or
//! whose name is empty, is dropped from a list; a list is cut at
//! [`MAX_THEMES`]; a name is cut at [`MAX_THEME_NAME_CHARS`].

use serde::{Deserialize, Serialize};
use stokesforge_core::NodeId;
use stokesforge_plot::{GraphTheme, ThemeOrigin, ThemePart, ThemeParts, MAX_THEME_NAME_CHARS};

use crate::convert::{self, ConvertError};
use crate::right_axis;
use crate::schema::PlotSpecRecord;
use crate::{PersistenceError, PersistenceResult};

/// Largest byte string [`decode_themes`] and [`decode_theme`] accept.
pub const MAX_THEME_BYTES: usize = 16 * 1024 * 1024;

/// A theme, flat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThemeRecord {
    #[serde(default)]
    pub(crate) name: String,
    /// Read only (#635): an older file marks a colours-only theme here; this
    /// version writes no flag, such a theme is one that sets Colours alone.
    #[serde(default, skip_serializing)]
    pub(crate) colors_only: bool,
    /// What the theme sets (#635): the sum of the `ThemePart::bit` of its
    /// parts. Absent from earlier files: `{Colours}` for a colours-only theme,
    /// else Colours, Fonts, Axes, Legend and Size. A bit this reader does not
    /// know is dropped. Always written by this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) parts: Option<u64>,
    /// The id the graphs' `theme` link names (#635), inside a project. Absent
    /// for a theme outside a project and for an earlier file (the project
    /// gives it one on opening).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) id: Option<u64>,
    /// Where the copy comes from (#649), inside a project: 1 Default, 2 User
    /// (**frozen** codes). Nothing is written for a copy of no known origin
    /// (`ThemeOrigin::File`); an absent or unknown number reads as File
    /// (invariant 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) origin: Option<u8>,
    pub(crate) style: PlotSpecRecord,
}

fn corrupt(detail: String) -> PersistenceError {
    PersistenceError::Corrupt {
        path: "theme".into(),
        detail,
    }
}

/// The frozen code of an origin (#649); nothing for File.
fn origin_code(origin: ThemeOrigin) -> Option<u8> {
    match origin {
        ThemeOrigin::File => None,
        ThemeOrigin::Default => Some(1),
        ThemeOrigin::User => Some(2),
    }
}

/// The origin a code names; absent or unknown reads as File.
fn origin_of(code: Option<u8>) -> ThemeOrigin {
    match code {
        Some(1) => ThemeOrigin::Default,
        Some(2) => ThemeOrigin::User,
        _ => ThemeOrigin::File,
    }
}

pub(crate) fn theme_to_record(theme: &GraphTheme) -> ThemeRecord {
    ThemeRecord {
        name: theme.name.clone(),
        colors_only: false,
        parts: Some(u64::from(theme.parts.bits())),
        id: theme.id.map(NodeId::raw),
        origin: origin_code(theme.origin),
        style: convert::plot_spec_to_record(&theme.style),
    }
}

pub(crate) fn record_to_theme(record: ThemeRecord) -> Result<GraphTheme, ConvertError> {
    let name: String = record
        .name
        .trim()
        .chars()
        .take(MAX_THEME_NAME_CHARS)
        .collect();
    let style = convert::record_to_plot_spec(right_axis::all_sides_left(record.style))?;
    let parts = match record.parts {
        Some(bits) => ThemeParts::from_bits(u8::try_from(bits & 0xff).unwrap_or(0)),
        None if record.colors_only => ThemeParts::only(ThemePart::Colours),
        None => ThemeParts::LEGACY_FULL,
    };
    Ok(GraphTheme {
        name,
        style,
        parts,
        id: record.id.map(NodeId::from_raw),
        origin: origin_of(record.origin),
    })
}

/// The records of a list of themes, for the `.stf`.
pub(crate) fn themes_to_records(themes: &[GraphTheme]) -> Vec<ThemeRecord> {
    themes.iter().map(theme_to_record).collect()
}

/// The themes of a list of records: undecodable or nameless ones dropped,
/// the list bounded like any store of themes.
pub(crate) fn records_to_themes(records: Vec<ThemeRecord>) -> Vec<GraphTheme> {
    stokesforge_plot::bounded_themes(
        records
            .into_iter()
            .filter_map(|record| record_to_theme(record).ok())
            .collect(),
    )
}

fn to_bytes<T: Serialize>(value: &T) -> PersistenceResult<Vec<u8>> {
    let mut bytes = Vec::new();
    value
        .serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map())
        .map_err(|err| corrupt(err.to_string()))?;
    Ok(bytes)
}

fn check_size(bytes: &[u8]) -> PersistenceResult<()> {
    if bytes.len() > MAX_THEME_BYTES {
        return Err(corrupt("theme data exceeds 16 MiB".into()));
    }
    Ok(())
}

/// One theme as bytes (MessagePack of its record).
pub fn encode_theme(theme: &GraphTheme) -> PersistenceResult<Vec<u8>> {
    to_bytes(&theme_to_record(theme))
}

/// One theme from [`encode_theme`] bytes. Any defect (not MessagePack, a
/// record that does not decode, an empty name, an out-of-bounds panel) is a
/// `Corrupt` error, never a panic. The name is cut at [`MAX_THEME_NAME_CHARS`].
pub fn decode_theme(bytes: &[u8]) -> PersistenceResult<GraphTheme> {
    check_size(bytes)?;
    let record: ThemeRecord =
        rmp_serde::from_slice(bytes).map_err(|err| corrupt(err.to_string()))?;
    let theme = record_to_theme(record).map_err(|err| corrupt(format!("{err:?}")))?;
    if theme.name.is_empty() {
        return Err(corrupt("theme without a name".into()));
    }
    Ok(theme)
}

/// A list of themes as bytes, in order.
pub fn encode_themes(themes: &[GraphTheme]) -> PersistenceResult<Vec<u8>> {
    to_bytes(&themes_to_records(themes))
}

/// A list of themes from [`encode_themes`] bytes. The bytes must be a valid
/// list (else `Corrupt`); inside it, a theme that does not decode is dropped
/// and the others are kept, the list is cut at [`MAX_THEMES`].
pub fn decode_themes(bytes: &[u8]) -> PersistenceResult<Vec<GraphTheme>> {
    check_size(bytes)?;
    let values: Vec<rmpv::Value> =
        rmp_serde::from_slice(bytes).map_err(|err| corrupt(err.to_string()))?;
    Ok(records_to_themes(values_to_records(values)))
}

/// The records a list of loose values holds: a value that is not a theme
/// record (a field of a type this reader does not know, a variant it has not
/// heard of) is dropped, the others stay. Goes through bytes: `rmpv`'s own
/// deserializer reads a unit variant written as a string differently from
/// `rmp_serde`.
fn values_to_records(values: Vec<rmpv::Value>) -> Vec<ThemeRecord> {
    values
        .into_iter()
        .filter_map(|value| {
            let mut bytes = Vec::new();
            rmpv::encode::write_value(&mut bytes, &value).ok()?;
            rmp_serde::from_slice::<ThemeRecord>(&bytes).ok()
        })
        .collect()
}

/// `deserialize_with` of `FileBody::project_themes`: one theme the reader
/// cannot decode (written by a newer version, or hostile) does not make the
/// project unreadable; it is dropped alone.
pub(crate) fn lenient_records<'de, D>(deserializer: D) -> Result<Vec<ThemeRecord>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let values = Vec::<rmpv::Value>::deserialize(deserializer)?;
    Ok(values_to_records(values))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stokesforge_plot::{PlotSpec, MAX_THEMES, THEMES};

    /// #769: a theme counts its layers, so it is never split.
    #[test]
    fn a_theme_with_a_right_curve_keeps_its_layers_and_reads_left() {
        let mut theme = GraphTheme::from_colors("t", &stokesforge_plot::THEMES[0]);
        let panel = theme.style.panels.get_mut(0).expect("panel");
        panel.series = vec![stokesforge_plot::SeriesSpec::new(NodeId::from_raw(1))];
        let mut record = theme_to_record(&theme);
        record.style.panels[0].series[0].axis = crate::schema::SeriesAxisRecord::Right;
        let read = record_to_theme(record).expect("reads");
        assert_eq!(read.style.panels.len(), 1);
        assert_eq!(read.style, theme.style);
    }

    fn sample(name: &str) -> GraphTheme {
        let mut spec = PlotSpec::empty("T");
        spec.background = "#112233".into();
        GraphTheme::capture(name, &spec)
    }

    #[test]
    fn one_theme_round_trips() {
        let theme = sample("Mine");
        assert_eq!(decode_theme(&encode_theme(&theme).unwrap()).unwrap(), theme);
        let colors = GraphTheme::from_colors("Dark", &THEMES[1]);
        assert_eq!(
            decode_theme(&encode_theme(&colors).unwrap()).unwrap(),
            colors
        );
    }

    /// #649: the origin round-trips with its frozen codes, nothing is written
    /// for File, and an unknown code reads as File. Witness: `record_to_theme`
    /// ignoring the origin fails the round trip.
    #[test]
    fn the_origin_round_trips_with_frozen_codes() {
        for (origin, code) in [
            (ThemeOrigin::File, None),
            (ThemeOrigin::Default, Some(1)),
            (ThemeOrigin::User, Some(2)),
        ] {
            let mut theme = sample("Light");
            theme.origin = origin;
            assert_eq!(theme_to_record(&theme).origin, code);
            assert_eq!(decode_theme(&encode_theme(&theme).unwrap()).unwrap(), theme);
        }
        let back = decode_theme(&record_bytes(&sample("x"), |r| r.origin = Some(99))).unwrap();
        assert_eq!(back.origin, ThemeOrigin::File);
    }

    #[test]
    fn a_list_round_trips_in_order() {
        let list = vec![sample("b"), sample("a"), sample("c")];
        assert_eq!(decode_themes(&encode_themes(&list).unwrap()).unwrap(), list);
        assert!(decode_themes(&encode_themes(&[]).unwrap())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        for bytes in [
            &b""[..],
            b"\xc1",
            b"not msgpack at all",
            &[0x91, 0xc1],
            &[0xdd, 0xff, 0xff, 0xff, 0xff],
        ] {
            assert!(decode_theme(bytes).is_err());
            assert!(decode_themes(bytes).is_err());
        }
    }

    #[test]
    fn nameless_theme_is_refused_and_dropped_from_a_list() {
        let mut nameless = sample("x");
        nameless.name = "   ".into();
        assert!(decode_theme(&encode_theme(&nameless).unwrap()).is_err());
        let list = vec![sample("keep"), nameless];
        let back = decode_themes(&encode_themes(&list).unwrap()).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, "keep");
    }

    #[test]
    fn a_hostile_record_in_a_list_is_dropped_the_others_stay() {
        let good = theme_to_record(&sample("good"));
        let mut bad = theme_to_record(&sample("bad"));
        bad.style.panels[0].row = u64::MAX;
        let bytes = to_bytes(&vec![good, bad]).unwrap();
        let back = decode_themes(&bytes).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].name, "good");
    }

    #[test]
    fn huge_name_and_long_list_are_bounded() {
        let mut long = sample("n");
        long.name = "é".repeat(10_000);
        let back = decode_theme(&encode_theme(&long).unwrap()).unwrap();
        assert_eq!(back.name.chars().count(), MAX_THEME_NAME_CHARS);
        let list: Vec<GraphTheme> = (0..MAX_THEMES + 50)
            .map(|i| sample(&format!("t{i}")))
            .collect();
        assert_eq!(
            decode_themes(&encode_themes(&list).unwrap()).unwrap().len(),
            MAX_THEMES
        );
    }

    fn record_bytes(theme: &GraphTheme, edit: impl FnOnce(&mut ThemeRecord)) -> Vec<u8> {
        let mut record = theme_to_record(theme);
        edit(&mut record);
        let mut bytes = to_bytes(&record).unwrap();
        // A record of an older file carried the colours-only flag, which this
        // version only reads: put it back by hand.
        if record.colors_only {
            let mut value: rmpv::Value = rmp_serde::from_slice(&bytes).unwrap();
            if let rmpv::Value::Map(entries) = &mut value {
                entries.push(("colors_only".into(), true.into()));
            }
            bytes.clear();
            rmpv::encode::write_value(&mut bytes, &value).unwrap();
        }
        bytes
    }

    #[test]
    fn parts_and_id_round_trip() {
        let mut theme = sample("Parts");
        theme.parts = ThemeParts::of(&[ThemePart::Fonts, ThemePart::Curves]);
        theme.id = Some(NodeId::from_raw(42));
        let back = decode_theme(&encode_theme(&theme).unwrap()).unwrap();
        assert_eq!(back, theme);
        // A theme outside a project has no id and writes none.
        let plain = sample("Plain");
        assert_eq!(theme_to_record(&plain).id, None);
        assert_eq!(
            decode_theme(&encode_theme(&plain).unwrap()).unwrap().id,
            None
        );
    }

    /// #635 reading rules for a record written before the parts: a
    /// colours-only theme sets Colours, a captured one everything but the
    /// curves. Witness: defaulting both to every part.
    #[test]
    fn a_record_without_parts_reads_by_its_kind() {
        let captured = sample("Captured");
        let back = decode_theme(&record_bytes(&captured, |r| r.parts = None)).unwrap();
        assert_eq!(back.parts, ThemeParts::LEGACY_FULL);
        assert!(!back.parts.contains(ThemePart::Curves));
        let colours = GraphTheme::from_colors("Dark", &THEMES[1]);
        let back = decode_theme(&record_bytes(&colours, |r| {
            r.parts = None;
            r.colors_only = true;
        }))
        .unwrap();
        assert_eq!(back.parts, ThemeParts::only(ThemePart::Colours));
    }

    /// Hostile bits (a part from the future, a number out of range) are
    /// masked, never a failure.
    #[test]
    fn hostile_parts_bits_are_masked() {
        let theme = sample("Bits");
        for (stored, expected) in [
            (0xffff_u64, ThemeParts::ALL),
            (u64::MAX, ThemeParts::ALL),
            (0x80, ThemeParts::NONE),
            (0x100 | 2, ThemeParts::only(ThemePart::Fonts)),
        ] {
            let back = decode_theme(&record_bytes(&theme, |r| r.parts = Some(stored))).unwrap();
            assert_eq!(back.parts, expected, "{stored:#x}");
        }
    }
}
