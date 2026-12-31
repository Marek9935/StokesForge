//! Text transport between instances, without a format version (#105).
//! MessagePack reuses the conversions of the `.stf`; hexadecimal lets the
//! text clipboard of egui carry it, the Wayland receiver included.
//! Each object is validated as an independent tree before being captured.

use std::fmt::Write;
use std::path::Path;

use serde::{Deserialize, Serialize};
use stokesforge_core::{NodeCopy, NodeId};

use crate::calculations::{copied_calculations_to_records, CalculationRecord};
use crate::schema::{FileBody, KindRecord, NodeRecord};
use crate::transposes::{copied_transposes_to_records, TransposeRecord};
use crate::{build_project, convert, is_retired, PersistenceError, PersistenceResult, MAX_NODE_ID};

/// Maximum size of the published text: 64 MiB, hexadecimal included.
pub const MAX_OBJECT_CLIPBOARD_BYTES: usize = 64 * 1024 * 1024;

/// The serializer stops at the cap before building a huge text.
struct ClipboardBuffer {
    bytes: Vec<u8>,
    limit: usize,
}

impl std::io::Write for ClipboardBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        if bytes.len() > self.limit.saturating_sub(self.bytes.len()) {
            return Err(std::io::Error::other("object clipboard exceeds 64 MiB"));
        }
        self.bytes.extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

const PREFIX: &str = "StokesForge Objects\n";

#[derive(Serialize, Deserialize)]
struct ClipboardRecord {
    origin: String,
    objects: Vec<Vec<NodeRecord>>,
    #[serde(default)]
    graph_data: Vec<Vec<(u64, Vec<NodeRecord>)>>,
    /// Calculations of each object whose outputs are inside it (#391).
    #[serde(default)]
    calculations: Vec<Vec<CalculationRecord>>,
    /// Transposed sheets of each object whose source is inside it (#391).
    #[serde(default)]
    transposes: Vec<Vec<TransposeRecord>>,
    /// Folders of each object that were in manual order (#425). Absent from
    /// an older text: every folder pastes automatic.
    #[serde(default)]
    manual_folders: Vec<Vec<u64>>,
}

/// Recognizes an object transport before a spreadsheet treats it as text.
pub fn is_object_clipboard(text: &str) -> bool {
    text.starts_with(PREFIX)
}

/// Encodes only the captured objects, without a temporary file.
pub fn encode_objects(origin: &str, copies: &[NodeCopy]) -> PersistenceResult<String> {
    let record = ClipboardRecord {
        origin: origin.into(),
        objects: copies.iter().map(copy_records).collect(),
        graph_data: copies
            .iter()
            .map(|copy| {
                copy.graph_data()
                    .iter()
                    .map(|(id, data)| (id.raw(), copy_records(data)))
                    .collect()
            })
            .collect(),
        calculations: copies
            .iter()
            .map(|copy| copied_calculations_to_records(copy.calculations()))
            .collect(),
        transposes: copies
            .iter()
            .map(|copy| copied_transposes_to_records(copy.transposes()))
            .collect(),
        manual_folders: copies
            .iter()
            .map(|copy| copy.manual_folders().iter().map(|id| id.raw()).collect())
            .collect(),
    };
    let mut buffer = ClipboardBuffer {
        bytes: Vec::new(),
        limit: (MAX_OBJECT_CLIPBOARD_BYTES - PREFIX.len()) / 2,
    };
    record
        .serialize(&mut rmp_serde::Serializer::new(&mut buffer).with_struct_map())
        .map_err(|err| corrupt(err.to_string()))?;
    let bytes = buffer.bytes;
    let mut text = String::with_capacity(PREFIX.len() + bytes.len() * 2);
    text.push_str(PREFIX);
    for byte in bytes {
        let _ = write!(text, "{byte:02x}");
    }
    Ok(text)
}

/// Decodes and validates the transport; the origin only serves to recognize
/// the internal references to the current project, never to compare its IDs.
pub fn decode_objects(text: &str) -> PersistenceResult<(String, Vec<NodeCopy>)> {
    if text.len() > MAX_OBJECT_CLIPBOARD_BYTES {
        return Err(corrupt("object clipboard exceeds 64 MiB".into()));
    }
    let payload = text
        .strip_prefix(PREFIX)
        .ok_or_else(|| corrupt("not an object clipboard".into()))?;
    if payload.len() % 2 != 0 {
        return Err(corrupt("truncated object clipboard".into()));
    }
    let bytes = payload
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let digit = |byte: u8| (byte as char).to_digit(16).map(|n| n as u8);
            match (digit(pair[0]), digit(pair[1])) {
                (Some(a), Some(b)) => Ok(a * 16 + b),
                _ => Err(corrupt("invalid hexadecimal data".into())),
            }
        })
        .collect::<PersistenceResult<Vec<_>>>()?;
    let mut record: ClipboardRecord =
        rmp_serde::from_slice(&bytes).map_err(|err| corrupt(err.to_string()))?;
    if record.objects.is_empty() {
        return Err(corrupt("empty object clipboard".into()));
    }
    if !record.graph_data.is_empty() && record.graph_data.len() != record.objects.len() {
        return Err(corrupt("invalid graph data count".into()));
    }
    for count in [record.calculations.len(), record.transposes.len()] {
        if count != 0 && count != record.objects.len() {
            return Err(corrupt("invalid calculation data count".into()));
        }
    }
    // A copied matrix (#785, an earlier version running beside this one) goes
    // with its graph data, which follows the objects one for one. One inside a
    // copied folder is dropped on build.
    let retired = |object: &Vec<NodeRecord>| object.first().is_some_and(is_retired);
    let mut keep = record.objects.iter().map(|object| !retired(object));
    record.graph_data.retain(|_| keep.next().unwrap_or(true));
    record.objects.retain(|object| !retired(object));
    let mut data = record.graph_data.into_iter();
    // The roots of one gesture are rebuilt in one project, so that a link
    // between two roots (calculation, transposed sheet, #391) survives and
    // each root keeps only what is inside the whole gesture.
    let mut copies = Vec::new();
    for copy in decode_copies(
        record.objects,
        record.calculations,
        record.transposes,
        record.manual_folders,
    )? {
        let dependencies = data
            .next()
            .unwrap_or_default()
            .into_iter()
            .map(|(graph, nodes)| {
                let mut copies = decode_copies(vec![nodes], Vec::new(), Vec::new(), Vec::new())?;
                Ok((NodeId::from_raw(graph), copies.remove(0)))
            })
            .collect::<PersistenceResult<Vec<_>>>()?;
        copies.push(copy.with_graph_data(dependencies).map_err(|source| {
            PersistenceError::InvalidModel {
                path: "clipboard".into(),
                source,
            }
        })?);
    }
    Ok((record.origin, copies))
}

fn copy_records(copy: &NodeCopy) -> Vec<NodeRecord> {
    copy.nodes()
        .iter()
        .map(|node| NodeRecord {
            id: node.id().raw(),
            name: node.name().into(),
            parent: node.parent().map(NodeId::raw),
            kind: convert::kind_to_record(node.kind()),
        })
        .collect()
}

fn decode_copies(
    objects: Vec<Vec<NodeRecord>>,
    calculations: Vec<Vec<CalculationRecord>>,
    transposes: Vec<Vec<TransposeRecord>>,
    manual_folders: Vec<Vec<u64>>,
) -> PersistenceResult<Vec<NodeCopy>> {
    let manual_folders: Vec<u64> = manual_folders.into_iter().flatten().collect();
    let calculations: Vec<CalculationRecord> = calculations.into_iter().flatten().collect();
    let transposes: Vec<TransposeRecord> = transposes.into_iter().flatten().collect();
    let mut roots = Vec::new();
    let mut nodes = Vec::new();
    for object in objects {
        roots.push(
            object
                .first()
                .ok_or_else(|| corrupt("empty object".into()))?
                .id,
        );
        nodes.extend(object);
    }
    let wrapper = nodes
        .iter()
        .map(|n| n.id)
        // A calculation id is not a node, but it must not become the wrapper.
        .chain(calculations.iter().map(|c| c.id))
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .filter(|id| *id <= MAX_NODE_ID)
        .ok_or_else(|| corrupt("invalid object identifiers".into()))?;
    for node in &mut nodes {
        if roots.contains(&node.id) {
            node.parent = Some(wrapper);
        }
    }
    nodes.insert(
        0,
        NodeRecord {
            id: wrapper,
            name: "Clipboard".into(),
            parent: None,
            kind: KindRecord::Folder {
                children: roots.clone(),
            },
        },
    );
    let project = build_project(
        FileBody {
            root: wrapper,
            next_id_hint: wrapper,
            nodes,
            saved_colors: Default::default(),
            project_themes: Default::default(),
            // Keys that are not folders of the objects are dropped on build.
            manual_order_folders: manual_folders,
            calculations,
            correction_traces: Default::default(),
            transposes,
            window_geometries: Default::default(),
            column_widths: Default::default(),
            document_graph: None,
            save_counter: 0,
        },
        Path::new("clipboard"),
    )?;
    let roots: Vec<NodeId> = roots.into_iter().map(NodeId::from_raw).collect();
    NodeCopy::capture_all(project.tree(), &roots).map_err(|source| PersistenceError::InvalidModel {
        path: "clipboard".into(),
        source,
    })
}

fn corrupt(detail: String) -> PersistenceError {
    PersistenceError::Corrupt {
        path: "clipboard".into(),
        detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn the_cap_stops_the_serializer_before_allocation() {
        let mut buffer = ClipboardBuffer {
            bytes: Vec::new(),
            limit: 4,
        };
        buffer.write_all(&[1, 2, 3, 4]).unwrap();
        assert!(buffer.write_all(&[5]).is_err());
        assert_eq!(buffer.bytes, [1, 2, 3, 4]);
        assert!(vec![0; 16]
            .serialize(&mut rmp_serde::Serializer::new(&mut buffer))
            .is_err());
        assert_eq!(buffer.bytes.len(), 4);
    }

    /// #425: the manual folders travel; a text written before the field
    /// existed (no `manual_folders` key) decodes with every folder automatic.
    #[test]
    fn manual_folders_travel_and_an_older_text_decodes_automatic() {
        use stokesforge_core::Project;
        let mut project = Project::new("P").unwrap();
        let root = project.root();
        let manual = project.add_folder(root, "Manual").unwrap();
        let auto = project.add_folder(manual, "Auto").unwrap();
        project.set_folder_manual_order(manual, true).unwrap();
        let copy = NodeCopy::capture(project.tree(), manual).unwrap();
        assert_eq!(copy.manual_folders(), [manual]);

        let text = encode_objects("origin", std::slice::from_ref(&copy)).unwrap();
        let (_, back) = decode_objects(&text).unwrap();
        assert_eq!(back[0].manual_folders().len(), 1);
        let name_of = |c: &NodeCopy, id: NodeId| {
            c.nodes()
                .iter()
                .find(|n| n.id() == id)
                .unwrap()
                .name()
                .to_string()
        };
        assert_eq!(name_of(&back[0], back[0].manual_folders()[0]), "Manual");
        assert!(back[0].nodes().iter().any(|n| n.name() == "Auto"));
        assert!(!back[0].manual_folders().contains(&auto));

        #[derive(Serialize)]
        struct Old {
            origin: String,
            objects: Vec<Vec<NodeRecord>>,
        }
        let old = Old {
            origin: "origin".into(),
            objects: vec![copy_records(&copy)],
        };
        let mut bytes = Vec::new();
        old.serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map())
            .unwrap();
        use std::fmt::Write as _;
        let mut text = String::from(PREFIX);
        for byte in bytes {
            let _ = write!(text, "{byte:02x}");
        }
        let (_, old_back) = decode_objects(&text).unwrap();
        assert!(old_back[0].manual_folders().is_empty());
    }
}
