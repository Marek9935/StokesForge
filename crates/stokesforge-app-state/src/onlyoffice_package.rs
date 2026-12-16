//! The OnlyOffice plugin as files (#611): what Preferences writes into the plugin
//! folder of OnlyOffice, and the URL scheme that starts the local bridge.
//!
//! The files of `integrations/onlyoffice/` are embedded in the program, so
//! installing the module never needs a file beside it.

use std::path::Path;

/// The folder of the plugin in OnlyOffice's plugin folder: its GUID, in braces.
pub const FOLDER: &str = "{4F7D2A60-9B1E-4C35-8A6D-2E0B5C3F7A11}";
/// The URL scheme the plugin opens to start the bridge (`plugin.js` has the same text).
pub const SCHEME: &str = "stokesforge-onlyoffice";

const CONFIG: &[u8] = include_bytes!("../../../integrations/onlyoffice/config.json");
const PAGE: &[u8] = include_bytes!("../../../integrations/onlyoffice/index.html");
const SCRIPT: &[u8] = include_bytes!("../../../integrations/onlyoffice/plugin.js");
const ICON: &[u8] = include_bytes!("../../../integrations/onlyoffice/icon.png");

/// The files of the plugin, by name.
pub fn files() -> [(&'static str, &'static [u8]); 4] {
    [
        ("config.json", CONFIG),
        ("index.html", PAGE),
        ("plugin.js", SCRIPT),
        ("icon.png", ICON),
    ]
}

/// What the scheme runs: the bridge, told by `--onlyoffice` (the URL is passed and ignored).
pub fn scheme_command(bridge: &Path) -> String {
    format!("\"{}\" --onlyoffice \"%1\"", bridge.display())
}
