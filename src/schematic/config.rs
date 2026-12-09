//! The layout config as written in JSON, and nothing else: no files, no geometry.
use serde::Deserialize;

pub(super) fn one() -> f64 {
    1.0
}
pub(super) fn default_size() -> f64 {
    14.0
}
pub(super) fn default_stroke() -> f64 {
    2.0
}

/// A wire endpoint: either `"component.pin"` or an absolute `[x, y]` point.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum Anchor {
    Pin(String),
    Point([f64; 2]),
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum TextAnchor {
    Start,
    #[default]
    Middle,
    Center,
    Centre,
    End,
}

impl TextAnchor {
    pub(super) fn svg(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Middle | Self::Center | Self::Centre => "middle",
            Self::End => "end",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Role {
    #[default]
    Text,
    Dim,
    Accent,
}

/// `at` is absolute for top-level texts, and an offset from the component centre for
/// texts listed inside a component. `y` is the text baseline. Text is never rotated.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TextCfg {
    pub(super) at: [f64; 2],
    pub(super) text: String,
    #[serde(default = "default_size")]
    pub(super) size: f64,
    #[serde(default)]
    pub(super) anchor: TextAnchor,
    #[serde(default)]
    pub(super) role: Role,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ComponentCfg {
    pub(super) id: String,
    pub(super) file: String,
    /// Centre of the component on the canvas.
    pub(super) at: [f64; 2],
    /// Clockwise degrees.
    #[serde(default)]
    pub(super) rotate: f64,
    #[serde(default = "one")]
    pub(super) scale: f64,
    /// Overrides the layout's `pin_inset` for this component.
    #[serde(default)]
    pub(super) pin_inset: Option<f64>,
    #[serde(default)]
    pub(super) texts: Vec<TextCfg>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WireCfg {
    pub(super) from: Anchor,
    pub(super) to: Anchor,
    /// Optional intermediate points. Diagonal segments are routed horizontally first.
    #[serde(default)]
    pub(super) via: Vec<[f64; 2]>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    pub(super) width: f64,
    pub(super) height: f64,
    #[serde(default = "default_stroke")]
    pub(super) stroke: f64,
    /// Distance (in the artwork's own units) between a viewBox edge and the end of the
    /// lead drawn there. Pins sit at the lead ends, so wires meet the artwork with no gap.
    #[serde(default)]
    pub(super) pin_inset: f64,
    #[serde(default)]
    pub(super) components: Vec<ComponentCfg>,
    #[serde(default)]
    pub(super) wires: Vec<WireCfg>,
    /// Filled dots where wires meet.
    #[serde(default)]
    pub(super) junctions: Vec<Anchor>,
    #[serde(default)]
    pub(super) texts: Vec<TextCfg>,
}
