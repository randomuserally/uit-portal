#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::tabs::{SECTIONS, Tab};

static GLOBAL_SURFACE_OPACITY_BITS: AtomicU32 = AtomicU32::new(1.0_f32.to_bits());

pub fn set_global_surface_opacity(opacity: f32) {
    let clamped = if opacity.is_finite() {
        opacity.clamp(0.15, 1.0)
    } else {
        1.0
    };
    GLOBAL_SURFACE_OPACITY_BITS.store(clamped.to_bits(), Ordering::Relaxed);
}

pub fn global_surface_opacity() -> f32 {
    f32::from_bits(GLOBAL_SURFACE_OPACITY_BITS.load(Ordering::Relaxed)).clamp(0.15, 1.0)
}

/// Applies the active global card/surface opacity to a `0xRRGGBB` color, returning `0xRRGGBBAA`
/// for `gpui::rgba(...)`.
pub fn surface_rgba(rgb_hex: u32) -> u32 {
    HexColor::new(rgb_hex).with_alpha(global_surface_opacity())
}

/// Theme colours the dashboard cards read at build time (same global pattern as the opacity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeColors {
    pub panel: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub subtle: u32,
    pub track: u32,
    pub input: u32,
    pub hover: u32,
    pub light: bool,
}

impl ThemeColors {
    pub fn from_theme(t: &ThemeConfig) -> Self {
        Self {
            panel: t.surface_background.as_u32(),
            border: t.border_color.as_u32(),
            text: t.text_primary.as_u32(),
            muted: t.text_secondary.as_u32(),
            subtle: t.surface_background.blend(t.text_primary, 0.06).as_u32(),
            track: t.surface_background.blend(t.text_primary, 0.14).as_u32(),
            input: t.app_background.as_u32(),
            hover: t.surface_background.blend(t.text_primary, 0.10).as_u32(),
            light: t.surface_background.relative_luminance() > 0.4,
        }
    }

    /// Mix the panel colour toward `hue` by `t` (a soft tinted background).
    pub fn mix(&self, hue: u32, t: f32) -> u32 {
        HexColor::new(self.panel).blend(HexColor::new(hue), t).as_u32()
    }

    /// `(background, foreground)` for a coloured chip/card that stays readable on this theme.
    pub fn tint(&self, hue: u32) -> (u32, u32) {
        let fg = if self.light {
            HexColor::new(hue).blend(HexColor::new(0), 0.4).as_u32()
        } else {
            hue
        };
        (self.mix(hue, if self.light { 0.16 } else { 0.14 }), fg)
    }
}

static GLOBAL_COLORS: std::sync::Mutex<Option<ThemeColors>> = std::sync::Mutex::new(None);

pub fn set_global_theme(theme: &ThemeConfig) {
    *GLOBAL_COLORS.lock().unwrap() = Some(ThemeColors::from_theme(theme));
}

pub fn theme_colors() -> ThemeColors {
    GLOBAL_COLORS
        .lock()
        .unwrap()
        .unwrap_or_else(|| ThemeColors::from_theme(&ThemeConfig::default()))
}

pub const MIN_WIDGET_WIDTH: f32 = 80.0;
pub const MIN_WIDGET_HEIGHT: f32 = 60.0;
pub const MIN_CANVAS_ZOOM: f32 = 0.25;
pub const MAX_CANVAS_ZOOM: f32 = 3.0;
pub const FALLBACK_GROUP_ID: &str = "chung";
pub const FALLBACK_GROUP_LABEL: &str = "CHUNG";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HexColor(pub u32);

impl HexColor {
    pub const fn new(rgb: u32) -> Self {
        Self(rgb & 0x00ff_ffff)
    }

    pub const fn as_u32(self) -> u32 {
        self.0 & 0x00ff_ffff
    }

    pub fn with_alpha(self, alpha: f32) -> u32 {
        let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
        (self.as_u32() << 8) | (a & 0xff)
    }

    pub fn blend(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u32, b: u32| -> u32 {
            ((a as f32) * (1.0 - t) + (b as f32) * t)
                .round()
                .clamp(0.0, 255.0) as u32
        };
        let r = lerp((self.0 >> 16) & 0xff, (other.0 >> 16) & 0xff);
        let g = lerp((self.0 >> 8) & 0xff, (other.0 >> 8) & 0xff);
        let b = lerp(self.0 & 0xff, other.0 & 0xff);
        Self::new((r << 16) | (g << 8) | b)
    }

    pub fn to_hex_string(self) -> String {
        format!("#{:06x}", self.as_u32())
    }

    pub fn parse_hex(input: &str) -> Option<Self> {
        let trimmed = input.trim().trim_start_matches('#');
        if trimmed.len() != 6 {
            return None;
        }
        u32::from_str_radix(trimmed, 16).ok().map(Self::new)
    }

    /// Relative luminance (WCAG 2.1) for contrast checking in the theme editor.
    pub fn relative_luminance(self) -> f32 {
        let r = ((self.0 >> 16) & 0xff) as f32 / 255.0;
        let g = ((self.0 >> 8) & 0xff) as f32 / 255.0;
        let b = (self.0 & 0xff) as f32 / 255.0;
        let linear = |c: f32| {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
    }

    /// Contrast ratio in `[1.0, 21.0]`. Values below `3.0` indicate poor readability.
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (lighter, darker) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (lighter + 0.05) / (darker + 0.05)
    }
}

impl Default for HexColor {
    fn default() -> Self {
        Self::new(0x0c1322)
    }
}

impl Serialize for HexColor {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_hex_string())
    }
}

impl<'de> Deserialize<'de> for HexColor {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum RawColor {
            Hex(String),
            Num(u32),
        }

        match RawColor::deserialize(deserializer)? {
            RawColor::Hex(s) => Self::parse_hex(&s)
                .ok_or_else(|| serde::de::Error::custom(format!("invalid hex color `{s}`"))),
            RawColor::Num(n) => Ok(Self::new(n)),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub experimental_enabled: bool,
    pub theme: ThemeConfig,
    pub background: BackgroundConfig,
    pub sidebar: SidebarConfig,
    pub dashboard: CustomDashboardConfig,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            experimental_enabled: false,
            theme: ThemeConfig::default(),
            background: BackgroundConfig::default(),
            sidebar: SidebarConfig::default(),
            dashboard: CustomDashboardConfig::default(),
        }
    }
}

impl UiConfig {
    pub fn sanitize(&mut self) {
        self.theme.border_radius = self.theme.border_radius.clamp(0.0, 32.0);
        self.theme.surface_opacity = if self.theme.surface_opacity.is_finite() {
            self.theme.surface_opacity.clamp(0.15, 1.0)
        } else {
            1.0
        };
        if self.theme.font_family.trim().is_empty() {
            self.theme.font_family = default_font_family();
        }
        self.background.opacity = self.background.opacity.clamp(0.0, 1.0);
        self.background.blur_intensity = self.background.blur_intensity.clamp(0.0, 1.0);
        self.sidebar.sanitize();
        self.dashboard.sanitize();
    }
}

fn default_primary_accent() -> HexColor {
    HexColor::new(0x0a627d)
}

fn default_app_background() -> HexColor {
    HexColor::new(0x0c1322)
}

fn default_surface_background() -> HexColor {
    HexColor::new(0x0f1420)
}

fn default_border_color() -> HexColor {
    HexColor::new(0x1e293b)
}

fn default_text_primary() -> HexColor {
    HexColor::new(0xe4f0f4)
}

fn default_text_secondary() -> HexColor {
    HexColor::new(0x94a3b8)
}

fn default_font_family() -> String {
    "Be Vietnam Pro".to_owned()
}

fn default_border_radius() -> f32 {
    12.0
}

fn default_surface_opacity() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemeConfig {
    pub primary_accent: HexColor,
    pub app_background: HexColor,
    pub surface_background: HexColor,
    pub border_color: HexColor,
    pub text_primary: HexColor,
    pub text_secondary: HexColor,
    pub font_family: String,
    pub border_radius: f32,
    pub surface_opacity: f32,
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            primary_accent: default_primary_accent(),
            app_background: default_app_background(),
            surface_background: default_surface_background(),
            border_color: default_border_color(),
            text_primary: default_text_primary(),
            text_secondary: default_text_secondary(),
            font_family: default_font_family(),
            border_radius: default_border_radius(),
            surface_opacity: default_surface_opacity(),
        }
    }
}

impl ThemeConfig {
    pub fn effective(config: &UiConfig) -> Self {
        if config.experimental_enabled {
            config.theme.clone()
        } else {
            Self::default()
        }
    }

    pub fn min_text_contrast(&self) -> f32 {
        self.text_primary
            .contrast_ratio(self.surface_background)
            .min(self.text_primary.contrast_ratio(self.app_background))
    }

    pub fn has_low_text_contrast(&self) -> bool {
        self.min_text_contrast() < 3.0
    }

    pub fn hover_accent(&self) -> HexColor {
        self.primary_accent.blend(self.app_background, 0.55)
    }

    pub fn titlebar_background(&self) -> HexColor {
        self.app_background.blend(self.surface_background, 0.55)
    }

    pub fn active_text_on_accent(&self) -> HexColor {
        let white = HexColor::new(0xffffff);
        let dark = HexColor::new(0x0b1220);
        if white.contrast_ratio(self.primary_accent) >= dark.contrast_ratio(self.primary_accent) {
            white
        } else {
            dark
        }
    }
}

const THEME_KEYS: &[&str] = &[
    "primary_accent",
    "app_background",
    "surface_background",
    "border_color",
    "text_primary",
    "text_secondary",
    "font_family",
    "border_radius",
    "surface_opacity",
];

/// Theme file text for export and for the downloadable sample.
pub fn theme_to_json(theme: &ThemeConfig) -> String {
    serde_json::to_string_pretty(theme).unwrap_or_default() + "\n"
}

/// Parses a theme file: either the bare theme object or a whole `ui_config.json` (uses its `theme`).
/// Missing fields keep their defaults; values are clamped like the editor does.
pub fn theme_from_json(text: &str) -> Result<ThemeConfig> {
    let mut value: serde_json::Value =
        serde_json::from_str(text).context("the file is not valid JSON")?;
    if let Some(inner) = value.get("theme").filter(|v| v.is_object()) {
        value = inner.clone();
    }
    let known = value
        .as_object()
        .is_some_and(|o| THEME_KEYS.iter().any(|k| o.contains_key(*k)));
    if !known {
        bail!("no theme fields found (expected e.g. `primary_accent`, `app_background`)");
    }
    let theme: ThemeConfig = serde_json::from_value(value).context("invalid theme value")?;
    let mut config = UiConfig {
        theme,
        ..UiConfig::default()
    };
    config.sanitize();
    Ok(config.theme)
}

pub const UI_PACK_FORMAT: &str = "uit-ui-pack";
pub const UI_PACK_VERSION: u64 = 1;

/// Drops everything that points at files on this machine (custom tab icons, image widgets),
/// so a pack is portable and an imported one cannot reference foreign paths.
fn strip_local_assets(config: &mut UiConfig) {
    strip_sidebar_assets(&mut config.sidebar);
    strip_dashboard_assets(&mut config.dashboard);
}

fn strip_sidebar_assets(sidebar: &mut SidebarConfig) {
    sidebar
        .tab_icons
        .retain(|_, icon| matches!(icon, IconSource::Builtin(_)));
}

fn strip_dashboard_assets(dashboard: &mut CustomDashboardConfig) {
    dashboard
        .widgets
        .retain(|w| !matches!(w.kind, WidgetKind::MediaCard { .. }));
}

/// "UI pack" file: theme + sidebar layout + "Trang của tôi" layout. Its keys match `ui_config.json`.
pub fn pack_to_json(config: &UiConfig) -> String {
    let mut c = config.clone();
    strip_local_assets(&mut c);
    let value = serde_json::json!({
        "format": UI_PACK_FORMAT,
        "version": UI_PACK_VERSION,
        "theme": c.theme,
        "sidebar": c.sidebar,
        "dashboard": c.dashboard,
    });
    serde_json::to_string_pretty(&value).unwrap_or_default() + "\n"
}

/// Applies a pack, a whole `ui_config.json`, or a bare theme object on top of `current`.
/// Returns the new config and the parts that were found. Nothing is changed on error.
pub fn apply_pack_json(current: &UiConfig, text: &str) -> Result<(UiConfig, Vec<&'static str>)> {
    let value: serde_json::Value =
        serde_json::from_str(text).context("the file is not valid JSON")?;
    if let Some(version) = value.get("version").and_then(|v| v.as_u64()) {
        if version > UI_PACK_VERSION {
            bail!("this file was made by a newer app version (pack version {version})");
        }
    }
    let mut next = current.clone();
    let mut parts = Vec::new();
    let part = |key: &str| value.get(key).filter(|v| v.is_object()).cloned();
    if let Some(v) = part("sidebar") {
        next.sidebar = serde_json::from_value(v).context("invalid `sidebar` section")?;
        strip_sidebar_assets(&mut next.sidebar);
        parts.push("thanh bên");
    }
    if let Some(v) = part("dashboard") {
        next.dashboard = serde_json::from_value(v).context("invalid `dashboard` section")?;
        strip_dashboard_assets(&mut next.dashboard);
        parts.push("Trang của tôi");
    }
    if part("theme").is_some() || parts.is_empty() {
        next.theme = theme_from_json(text)?;
        parts.insert(0, "theme");
    }
    next.sanitize();
    Ok((next, parts))
}

pub struct ThemePreset {
    pub name: &'static str,
    pub primary_accent: u32,
    pub app_background: u32,
    pub surface_background: u32,
    pub border_color: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
}

impl ThemePreset {
    pub fn apply_to(&self, theme: &mut ThemeConfig) {
        theme.primary_accent = HexColor::new(self.primary_accent);
        theme.app_background = HexColor::new(self.app_background);
        theme.surface_background = HexColor::new(self.surface_background);
        theme.border_color = HexColor::new(self.border_color);
        theme.text_primary = HexColor::new(self.text_primary);
        theme.text_secondary = HexColor::new(self.text_secondary);
    }
}

pub const THEME_PRESETS: &[ThemePreset] = &[
    ThemePreset {
        name: "UIT Dark",
        primary_accent: 0x0a627d,
        app_background: 0x0c1322,
        surface_background: 0x0f1420,
        border_color: 0x1e293b,
        text_primary: 0xe4f0f4,
        text_secondary: 0x94a3b8,
    },
    ThemePreset {
        name: "Ocean Blue",
        primary_accent: 0x2563eb,
        app_background: 0x0a1020,
        surface_background: 0x111b33,
        border_color: 0x223254,
        text_primary: 0xf1f5f9,
        text_secondary: 0x93c5fd,
    },
    ThemePreset {
        name: "Midnight Violet",
        primary_accent: 0x7c3aed,
        app_background: 0x110c1f,
        surface_background: 0x1a1330,
        border_color: 0x322558,
        text_primary: 0xf3e8ff,
        text_secondary: 0xc4b5fd,
    },
    ThemePreset {
        name: "Emerald Slate",
        primary_accent: 0x059669,
        app_background: 0x081714,
        surface_background: 0x0e231f,
        border_color: 0x1b3e37,
        text_primary: 0xecfdf5,
        text_secondary: 0x6ee7b7,
    },
    ThemePreset {
        name: "Rose Dusk",
        primary_accent: 0xe11d48,
        app_background: 0x190d14,
        surface_background: 0x26141f,
        border_color: 0x472338,
        text_primary: 0xffe4e6,
        text_secondary: 0xfda4af,
    },
    ThemePreset {
        name: "Warm Light",
        primary_accent: 0x0284c7,
        app_background: 0xf1f5f9,
        surface_background: 0xffffff,
        border_color: 0xcbd5e1,
        text_primary: 0x0f172a,
        text_secondary: 0x475569,
    },
];

pub const FONT_FAMILY_OPTIONS: &[&str] = &[
    "Be Vietnam Pro",
    "Segoe UI",
    "Arial",
    "Tahoma",
    "Georgia",
    "Consolas",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackgroundConfig {
    pub image_asset: Option<PathBuf>,
    pub opacity: f32,
    pub blur_intensity: f32,
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            image_asset: None,
            opacity: 0.35,
            blur_intensity: 0.4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum IconSource {
    Builtin(String),
    CustomImage(PathBuf),
}

impl Default for IconSource {
    fn default() -> Self {
        Self::Builtin("layout-dashboard".to_owned())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarGroupConfig {
    pub id: String,
    pub label: String,
    pub collapsed: bool,
    pub tabs: Vec<Tab>,
}

impl Default for SidebarGroupConfig {
    fn default() -> Self {
        Self {
            id: FALLBACK_GROUP_ID.to_owned(),
            label: FALLBACK_GROUP_LABEL.to_owned(),
            collapsed: false,
            tabs: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SidebarConfig {
    pub groups: Vec<SidebarGroupConfig>,
    pub tab_labels: HashMap<Tab, String>,
    pub tab_icons: HashMap<Tab, IconSource>,
}

impl Default for SidebarConfig {
    fn default() -> Self {
        Self {
            groups: default_sidebar_groups(),
            tab_labels: HashMap::new(),
            tab_icons: HashMap::new(),
        }
    }
}

pub fn default_sidebar_groups() -> Vec<SidebarGroupConfig> {
    SECTIONS
        .iter()
        .enumerate()
        .map(|(idx, (header, tabs))| SidebarGroupConfig {
            id: format!("section-{idx}"),
            label: (*header).to_owned(),
            collapsed: false,
            tabs: tabs.to_vec(),
        })
        .collect()
}

impl SidebarConfig {
    /// Ensures `Tab::CaiDat` and `Tab::TrangCuaToi` are never stored in regular groups,
    /// deduplicates tabs, and ensures every standard portal tab remains accessible.
    pub fn sanitize(&mut self) {
        if self.groups.is_empty() {
            self.groups = default_sidebar_groups();
        }

        let mut seen = HashSet::new();
        for group in &mut self.groups {
            group.tabs.retain(|tab| {
                *tab != Tab::CaiDat && *tab != Tab::TrangCuaToi && seen.insert(*tab)
            });
        }

        // A tab added in a newer version goes back to its default section (at its default
        // position) when that group still exists; otherwise it falls through to "CHUNG".
        let mut missing: Vec<Tab> = Vec::new();
        for (header, tabs) in SECTIONS {
            for (index, tab) in tabs.iter().enumerate() {
                if seen.contains(tab) {
                    continue;
                }
                match self.groups.iter_mut().find(|g| g.label == *header) {
                    Some(group) => group.tabs.insert(index.min(group.tabs.len()), *tab),
                    None => missing.push(*tab),
                }
            }
        }

        if !missing.is_empty() {
            self.append_to_fallback_group(missing);
        }
    }

    /// Deletes a group by ID, moving any tabs it contained into the fallback `"CHUNG"` group
    /// so no portal pages are ever lost or orphaned.
    pub fn delete_group(&mut self, group_id: &str) {
        let Some(index) = self.groups.iter().position(|g| g.id == group_id) else {
            return;
        };
        let removed = self.groups.remove(index);
        if !removed.tabs.is_empty() {
            self.append_to_fallback_group(removed.tabs);
        }
    }

    fn append_to_fallback_group(&mut self, tabs: Vec<Tab>) {
        if let Some(fallback) = self
            .groups
            .iter_mut()
            .find(|g| g.id == FALLBACK_GROUP_ID || g.label.eq_ignore_ascii_case(FALLBACK_GROUP_LABEL))
        {
            fallback.tabs.extend(tabs);
        } else {
            self.groups.push(SidebarGroupConfig {
                id: FALLBACK_GROUP_ID.to_owned(),
                label: FALLBACK_GROUP_LABEL.to_owned(),
                collapsed: false,
                tabs,
            });
        }
    }

    pub fn display_label(&self, tab: Tab) -> String {
        if tab == Tab::CaiDat {
            return Tab::CaiDat.label().to_owned();
        }
        self.tab_labels
            .get(&tab)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| tab.label().to_owned())
    }

    pub fn icon_for_tab(&self, tab: Tab, default_icon_name: &str) -> IconSource {
        if tab == Tab::CaiDat {
            return IconSource::Builtin(default_icon_name.to_owned());
        }
        self.tab_icons
            .get(&tab)
            .cloned()
            .unwrap_or_else(|| IconSource::Builtin(default_icon_name.to_owned()))
    }

    pub fn add_group(&mut self, label: String) -> String {
        let trimmed = label.trim();
        let final_label = if trimmed.is_empty() {
            "NHÓM MỚI".to_owned()
        } else {
            trimmed.to_owned()
        };
        let mut next_index = self.groups.len() + 1;
        let id = loop {
            let candidate = format!("custom-group-{next_index}");
            if self.groups.iter().all(|g| g.id != candidate) {
                break candidate;
            }
            next_index += 1;
        };
        self.groups.push(SidebarGroupConfig {
            id: id.clone(),
            label: final_label,
            collapsed: false,
            tabs: Vec::new(),
        });
        id
    }

    pub fn rename_group(&mut self, group_id: &str, new_label: String) {
        let trimmed = new_label.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
            group.label = trimmed.to_owned();
        }
    }

    pub fn toggle_group_collapsed(&mut self, group_id: &str) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
            group.collapsed = !group.collapsed;
        }
    }

    pub fn move_group(&mut self, group_id: &str, delta: isize) {
        let Some(idx) = self.groups.iter().position(|g| g.id == group_id) else {
            return;
        };
        let target = idx as isize + delta;
        if target < 0 || target as usize >= self.groups.len() {
            return;
        }
        let group = self.groups.remove(idx);
        self.groups.insert(target as usize, group);
    }

    /// Moves a tab into `target_group_id`, optionally right before `before_tab`.
    /// Protects `Tab::CaiDat` (pinned) and `Tab::TrangCuaToi` (top dashboard).
    pub fn move_tab_to_group(
        &mut self,
        tab: Tab,
        target_group_id: &str,
        before_tab: Option<Tab>,
    ) {
        if tab == Tab::CaiDat || tab == Tab::TrangCuaToi {
            return;
        }
        if before_tab == Some(tab) {
            return;
        }
        if self.groups.iter().all(|g| g.id != target_group_id) {
            return;
        }

        for group in &mut self.groups {
            group.tabs.retain(|&existing| existing != tab);
        }

        if let Some(target_group) = self.groups.iter_mut().find(|g| g.id == target_group_id) {
            target_group.collapsed = false;
            if let Some(anchor) = before_tab
                && let Some(pos) = target_group.tabs.iter().position(|&t| t == anchor)
            {
                target_group.tabs.insert(pos, tab);
            } else {
                target_group.tabs.push(tab);
            }
        }
    }

    pub fn rename_tab(&mut self, tab: Tab, label: String) {
        if tab == Tab::CaiDat {
            return;
        }
        let trimmed = label.trim();
        if trimmed.is_empty() || trimmed == tab.label() {
            self.tab_labels.remove(&tab);
        } else {
            self.tab_labels.insert(tab, trimmed.to_owned());
        }
    }

    pub fn set_tab_icon(&mut self, tab: Tab, icon: Option<IconSource>) {
        if tab == Tab::CaiDat {
            return;
        }
        match icon {
            Some(source) => {
                self.tab_icons.insert(tab, source);
            }
            None => {
                self.tab_icons.remove(&tab);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViewportMode {
    #[default]
    Locked,
    Unlocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GridRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Default for GridRect {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            w: 4,
            h: 3,
        }
    }
}

impl GridRect {
    pub fn sanitized(self) -> Self {
        Self {
            x: self.x,
            y: self.y,
            w: self.w.max(1),
            h: self.h.max(1),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Default for CanvasRect {
    fn default() -> Self {
        Self {
            x: 40.0,
            y: 40.0,
            w: 320.0,
            h: 200.0,
        }
    }
}

impl CanvasRect {
    pub fn clamped(self) -> Self {
        Self {
            x: if self.x.is_finite() { self.x } else { 0.0 },
            y: if self.y.is_finite() { self.y } else { 0.0 },
            w: if self.w.is_finite() {
                self.w.max(MIN_WIDGET_WIDTH)
            } else {
                MIN_WIDGET_WIDTH
            },
            h: if self.h.is_finite() {
                self.h.max(MIN_WIDGET_HEIGHT)
            } else {
                MIN_WIDGET_HEIGHT
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardStyleOverride {
    pub background_color: Option<HexColor>,
    pub opacity: Option<f32>,
    pub border_color: Option<HexColor>,
    pub border_radius: Option<f32>,
    pub font_size: Option<f32>,
    pub padding: Option<f32>,
    pub hide_titlebar: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PortalWidgetType {
    // Trang chủ cards
    StudentHeader,
    StatCumulativeGpa,
    StatAccumulatedCredits,
    StatConductScore,
    StatPrevSemesterGpa,
    SchoolAnnouncements,
    TodayTimetable,
    PendingServices,
    AcademicAdvisor,
    GpaTrend,
    // Học vụ & Điểm
    ScoreTable,
    CtdtProgress,
    ConductScore,
    ExamSchedule,
    Tuition,
    // Băng thông (NMS)
    BandwidthDaily,
    Bandwidth,
    BandwidthStats,
    BandwidthSessions,
}

impl PortalWidgetType {
    pub const ALL: [Self; 19] = [
        Self::StudentHeader,
        Self::StatCumulativeGpa,
        Self::StatAccumulatedCredits,
        Self::StatConductScore,
        Self::StatPrevSemesterGpa,
        Self::SchoolAnnouncements,
        Self::TodayTimetable,
        Self::PendingServices,
        Self::AcademicAdvisor,
        Self::GpaTrend,
        Self::ScoreTable,
        Self::CtdtProgress,
        Self::ConductScore,
        Self::ExamSchedule,
        Self::Tuition,
        Self::BandwidthDaily,
        Self::Bandwidth,
        Self::BandwidthStats,
        Self::BandwidthSessions,
    ];

    pub fn category(self) -> &'static str {
        match self {
            Self::StudentHeader
            | Self::StatCumulativeGpa
            | Self::StatAccumulatedCredits
            | Self::StatConductScore
            | Self::StatPrevSemesterGpa
            | Self::SchoolAnnouncements
            | Self::TodayTimetable
            | Self::PendingServices
            | Self::AcademicAdvisor
            | Self::GpaTrend => "TRANG CHỦ",
            Self::ScoreTable
            | Self::CtdtProgress
            | Self::ConductScore
            | Self::ExamSchedule
            | Self::Tuition => "HỌC VỤ & ĐIỂM",
            Self::BandwidthDaily
            | Self::Bandwidth
            | Self::BandwidthStats
            | Self::BandwidthSessions => "BĂNG THÔNG (NMS)",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::StudentHeader => "Thẻ sinh viên",
            Self::StatCumulativeGpa => "GPA Tích lũy",
            Self::StatAccumulatedCredits => "Số TC Tích lũy",
            Self::StatConductScore => "Chỉ số Điểm rèn luyện",
            Self::StatPrevSemesterGpa => "GPA Học kỳ trước",
            Self::SchoolAnnouncements => "Thông báo nhà trường",
            Self::TodayTimetable => "Thời khóa biểu hôm nay",
            Self::PendingServices => "Dịch vụ đang xử lý",
            Self::AcademicAdvisor => "Cố vấn học tập",
            Self::GpaTrend => "Diễn biến GPA",
            Self::ScoreTable => "Bảng điểm / GPA",
            Self::CtdtProgress => "Tiến độ CTĐT",
            Self::ConductScore => "Điểm rèn luyện chi tiết",
            Self::ExamSchedule => "Lịch thi",
            Self::Tuition => "Học phí",
            Self::BandwidthDaily => "Băng thông hôm nay (NMS)",
            Self::Bandwidth => "Băng thông tháng (NMS)",
            Self::BandwidthStats => "Thống kê băng thông (NMS)",
            Self::BandwidthSessions => "Phiên kết nối mạng (NMS)",
        }
    }

    pub fn default_icon_name(self) -> &'static str {
        match self {
            Self::StudentHeader => "circle-user-round",
            Self::StatCumulativeGpa | Self::StatPrevSemesterGpa => "trending-up",
            Self::StatAccumulatedCredits => "book-open",
            Self::StatConductScore | Self::ConductScore => "award",
            Self::SchoolAnnouncements => "megaphone",
            Self::TodayTimetable => "calendar-days",
            Self::PendingServices => "inbox",
            Self::AcademicAdvisor => "user-check",
            Self::GpaTrend => "chart-line",
            Self::ScoreTable | Self::CtdtProgress => "graduation-cap",
            Self::ExamSchedule => "calendar-check-2",
            Self::Tuition => "wallet",
            Self::BandwidthDaily
            | Self::Bandwidth
            | Self::BandwidthStats
            | Self::BandwidthSessions => "wifi",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaObjectFit {
    #[default]
    Cover,
    Contain,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WidgetKind {
    PortalData {
        widget: PortalWidgetType,
    },
    TemplateCard {
        #[serde(default)]
        content: String,
    },
    MediaCard {
        asset_path: PathBuf,
        #[serde(default)]
        object_fit: MediaObjectFit,
        #[serde(default)]
        overlay_text: Option<String>,
    },
}

impl Default for WidgetKind {
    fn default() -> Self {
        Self::TemplateCard {
            content: String::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DashboardWidget {
    pub id: String,
    pub title: String,
    pub icon: Option<IconSource>,
    pub kind: WidgetKind,
    pub grid: GridRect,
    pub canvas: CanvasRect,
    pub z_index: i32,
    pub style: CardStyleOverride,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomDashboardConfig {
    pub viewport_mode: ViewportMode,
    pub toolbar_hidden: bool,
    pub canvas_pan_x: f32,
    pub canvas_pan_y: f32,
    pub canvas_zoom: f32,
    pub widgets: Vec<DashboardWidget>,
}

impl Default for CustomDashboardConfig {
    fn default() -> Self {
        Self {
            viewport_mode: ViewportMode::Locked,
            toolbar_hidden: false,
            canvas_pan_x: 0.0,
            canvas_pan_y: 0.0,
            canvas_zoom: 1.0,
            widgets: Vec::new(),
        }
    }
}

impl CustomDashboardConfig {
    pub fn sanitize(&mut self) {
        if !self.canvas_pan_x.is_finite() {
            self.canvas_pan_x = 0.0;
        }
        if !self.canvas_pan_y.is_finite() {
            self.canvas_pan_y = 0.0;
        }
        self.canvas_zoom = if self.canvas_zoom.is_finite() {
            self.canvas_zoom.clamp(MIN_CANVAS_ZOOM, MAX_CANVAS_ZOOM)
        } else {
            1.0
        };
        for widget in &mut self.widgets {
            widget.grid = widget.grid.sanitized();
            widget.canvas = widget.canvas.clamped();
            if let Some(opacity) = widget.style.opacity.as_mut() {
                *opacity = opacity.clamp(0.0, 1.0);
            }
            if let Some(radius) = widget.style.border_radius.as_mut() {
                *radius = radius.clamp(0.0, 32.0);
            }
            if let Some(font_size) = widget.style.font_size.as_mut() {
                *font_size = font_size.clamp(10.0, 32.0);
            }
            if let Some(padding) = widget.style.padding.as_mut() {
                *padding = padding.clamp(4.0, 40.0);
            }
        }
    }

    /// Computes dynamic grid dimensions `(cols, rows)` from the placed widgets without hardcoding
    /// a fixed row or column count.
    pub fn dynamic_grid_dimensions(&self) -> (u32, u32) {
        if self.widgets.is_empty() {
            return (1, 1);
        }
        let cols = self
            .widgets
            .iter()
            .map(|w| w.grid.x.saturating_add(w.grid.w.max(1)))
            .max()
            .unwrap_or(1)
            .max(1);
        let rows = self
            .widgets
            .iter()
            .map(|w| w.grid.y.saturating_add(w.grid.h.max(1)))
            .max()
            .unwrap_or(1)
            .max(1);
        (cols, rows)
    }

    pub fn reset_canvas_view(&mut self) {
        self.canvas_pan_x = 0.0;
        self.canvas_pan_y = 0.0;
        self.canvas_zoom = 1.0;
    }

    pub fn bring_to_front(&mut self, widget_id: &str) {
        let max_z = self.widgets.iter().map(|w| w.z_index).max().unwrap_or(0);
        if let Some(widget) = self.widgets.iter_mut().find(|w| w.id == widget_id) {
            widget.z_index = max_z.saturating_add(1);
        }
    }

    pub fn send_to_back(&mut self, widget_id: &str) {
        let min_z = self.widgets.iter().map(|w| w.z_index).min().unwrap_or(0);
        if let Some(widget) = self.widgets.iter_mut().find(|w| w.id == widget_id) {
            widget.z_index = min_z.saturating_sub(1);
        }
    }

    pub fn add_widget(&mut self, title: String, kind: WidgetKind) -> String {
        let mut idx = self.widgets.len() + 1;
        let id = loop {
            let candidate = format!("widget-{idx}");
            if self.widgets.iter().all(|w| w.id != candidate) {
                break candidate;
            }
            idx += 1;
        };

        let next_z = self
            .widgets
            .iter()
            .map(|w| w.z_index)
            .max()
            .unwrap_or(0)
            .saturating_add(1);

        // Find a clean non-overlapping grid cell below or beside existing widgets.
        let (cols, rows) = if self.widgets.is_empty() {
            (2, 0)
        } else {
            self.dynamic_grid_dimensions()
        };
        let grid_w = 2.min(cols.max(1));
        let grid_h = 2;
        let grid_y = if self.widgets.is_empty() { 0 } else { rows };

        // Cascade canvas coordinates cleanly near origin so new cards are immediately visible.
        let offset = (self.widgets.len() % 8) as f32 * 28.0;
        let canvas = CanvasRect {
            x: 40.0 + offset,
            y: 40.0 + offset,
            w: 320.0,
            h: 210.0,
        }
        .clamped();

        let default_icon = match &kind {
            WidgetKind::PortalData { widget } => {
                Some(IconSource::Builtin(widget.default_icon_name().to_owned()))
            }
            WidgetKind::TemplateCard { .. } => Some(IconSource::Builtin("file-text".to_owned())),
            WidgetKind::MediaCard { .. } => Some(IconSource::Builtin("image".to_owned())),
        };

        self.widgets.push(DashboardWidget {
            id: id.clone(),
            title,
            icon: default_icon,
            kind,
            grid: GridRect {
                x: 0,
                y: grid_y,
                w: grid_w,
                h: grid_h,
            },
            canvas,
            z_index: next_z,
            style: CardStyleOverride::default(),
        });

        id
    }

    pub fn remove_widget(&mut self, widget_id: &str) {
        self.widgets.retain(|w| w.id != widget_id);
    }

    pub fn create_starter_widgets(&mut self) {
        self.widgets = vec![
            DashboardWidget {
                id: "starter-tkb".to_owned(),
                title: "TKB Hôm nay".to_owned(),
                icon: Some(IconSource::Builtin("calendar-days".to_owned())),
                kind: WidgetKind::PortalData {
                    widget: PortalWidgetType::TodayTimetable,
                },
                grid: GridRect {
                    x: 0,
                    y: 0,
                    w: 4,
                    h: 2,
                },
                canvas: CanvasRect {
                    x: 40.0,
                    y: 40.0,
                    w: 420.0,
                    h: 230.0,
                },
                z_index: 1,
                style: CardStyleOverride::default(),
            },
            DashboardWidget {
                id: "starter-gpa".to_owned(),
                title: "Bảng điểm / GPA".to_owned(),
                icon: Some(IconSource::Builtin("graduation-cap".to_owned())),
                kind: WidgetKind::PortalData {
                    widget: PortalWidgetType::ScoreTable,
                },
                grid: GridRect {
                    x: 4,
                    y: 0,
                    w: 2,
                    h: 2,
                },
                canvas: CanvasRect {
                    x: 490.0,
                    y: 40.0,
                    w: 280.0,
                    h: 230.0,
                },
                z_index: 2,
                style: CardStyleOverride::default(),
            },
            DashboardWidget {
                id: "starter-drl".to_owned(),
                title: "Điểm rèn luyện".to_owned(),
                icon: Some(IconSource::Builtin("award".to_owned())),
                kind: WidgetKind::PortalData {
                    widget: PortalWidgetType::ConductScore,
                },
                grid: GridRect {
                    x: 0,
                    y: 2,
                    w: 3,
                    h: 2,
                },
                canvas: CanvasRect {
                    x: 40.0,
                    y: 300.0,
                    w: 340.0,
                    h: 210.0,
                },
                z_index: 3,
                style: CardStyleOverride::default(),
            },
            DashboardWidget {
                id: "starter-note".to_owned(),
                title: "Ghi chú nhanh".to_owned(),
                icon: Some(IconSource::Builtin("sparkles".to_owned())),
                kind: WidgetKind::TemplateCard {
                    content: "GPA hiện tại:\n**{score_board.gpa}**/10\nĐRL: **{training.point}**"
                        .to_owned(),
                },
                grid: GridRect {
                    x: 3,
                    y: 2,
                    w: 3,
                    h: 2,
                },
                canvas: CanvasRect {
                    x: 410.0,
                    y: 300.0,
                    w: 360.0,
                    h: 210.0,
                },
                z_index: 4,
                style: CardStyleOverride::default(),
            },
        ];
    }
}

pub fn app_config_dir() -> Result<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let app_data = std::env::var_os("APPDATA")
            .context("the Windows application data directory is unavailable")?;
        Ok(PathBuf::from(app_data).join("UITClient"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
            return Ok(PathBuf::from(xdg).join("UITClient"));
        }
        let home = std::env::var_os("HOME").context("the user home directory is unavailable")?;
        Ok(PathBuf::from(home).join(".config").join("UITClient"))
    }
}

pub fn ui_config_path() -> Result<PathBuf> {
    Ok(app_config_dir()?.join("ui_config.json"))
}

pub fn custom_assets_dir() -> Result<PathBuf> {
    Ok(app_config_dir()?.join("custom_assets"))
}

pub fn load() -> Result<UiConfig> {
    let path = ui_config_path()?;
    if !path.exists() {
        let mut config = UiConfig::default();
        if let Ok(legacy) = crate::user_settings::load() {
            config.experimental_enabled = legacy.customizable_enabled;
        }
        config.sanitize();
        return Ok(config);
    }
    load_from(&path)
}

pub fn save(config: &UiConfig) -> Result<()> {
    let mut sanitized = config.clone();
    sanitized.sanitize();
    save_to(&ui_config_path()?, &sanitized)
}

pub fn reset_to_default() -> Result<UiConfig> {
    let default_config = UiConfig::default();
    save(&default_config)?;
    Ok(default_config)
}

pub fn load_from(path: &Path) -> Result<UiConfig> {
    match std::fs::read(path) {
        Ok(contents) => {
            let mut config: UiConfig =
                serde_json::from_slice(&contents).context("could not parse ui_config.json")?;
            config.sanitize();
            Ok(config)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut config = UiConfig::default();
            config.sanitize();
            Ok(config)
        }
        Err(error) => Err(error).context("could not read ui_config.json"),
    }
}

pub fn save_to(path: &Path, config: &UiConfig) -> Result<()> {
    let parent = path
        .parent()
        .context("the UI config path has no parent directory")?;
    std::fs::create_dir_all(parent).context("could not create the UI config directory")?;
    let contents =
        serde_json::to_vec_pretty(config).context("could not serialize ui_config.json")?;
    std::fs::write(path, contents).context("could not write ui_config.json")
}

/// Copies a user-selected local image into `custom_assets/` with a deterministic hashed filename
/// so moving or deleting the original file never breaks the UI. Returns the relative filename
/// stored inside `custom_assets/`.
pub fn cache_asset_file(source: &Path) -> Result<PathBuf> {
    let assets_dir = custom_assets_dir()?;
    cache_asset_file_in(source, &assets_dir)
}

pub fn cache_asset_file_in(source: &Path, assets_dir: &Path) -> Result<PathBuf> {
    let bytes = std::fs::read(source)
        .with_context(|| format!("could not read asset file `{}`", source.display()))?;
    if bytes.is_empty() {
        bail!("asset file `{}` is empty", source.display());
    }

    let ext = source
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.trim().to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_else(|| "bin".to_owned());

    let hash = fnv1a_128_hex(&bytes);
    let filename = format!("{hash}.{ext}");

    std::fs::create_dir_all(assets_dir).context("could not create custom_assets directory")?;
    let destination = assets_dir.join(&filename);
    if !destination.exists() {
        std::fs::write(&destination, &bytes).with_context(|| {
            format!(
                "could not cache asset file into `{}`",
                destination.display()
            )
        })?;
    }

    Ok(PathBuf::from(filename))
}

/// Resolves a stored asset path against `custom_assets/`. Never panics if the file is missing;
/// logs a warning and returns `None` so callers can render a clean fallback.
pub fn resolve_cached_asset(stored_path: &Path) -> Option<PathBuf> {
    let assets_dir = match custom_assets_dir() {
        Ok(dir) => dir,
        Err(error) => {
            eprintln!("UIT-P Client: could not locate custom_assets directory: {error:#}");
            return None;
        }
    };
    resolve_cached_asset_in(stored_path, &assets_dir)
}

pub fn resolve_cached_asset_in(stored_path: &Path, assets_dir: &Path) -> Option<PathBuf> {
    let candidate = if stored_path.is_absolute() {
        stored_path.to_path_buf()
    } else {
        assets_dir.join(stored_path)
    };

    if candidate.is_file() {
        Some(candidate)
    } else {
        eprintln!(
            "UIT-P Client: cached asset missing or unreadable: `{}`",
            candidate.display()
        );
        None
    }
}

fn fnv1a_128_hex(data: &[u8]) -> String {
    const OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash = OFFSET_BASIS;
    for &byte in data {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    format!("{hash:032x}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn ui_pack_round_trips_layout_and_drops_local_assets() {
        let mut config = UiConfig::default();
        config.theme.primary_accent = HexColor::new(0x123456);
        config.sidebar.rename_tab(Tab::BangDiem, "Điểm".to_owned());
        config
            .sidebar
            .tab_icons
            .insert(Tab::BangDiem, IconSource::CustomImage("a/b.png".into()));
        config.dashboard.create_starter_widgets();
        let before = config.dashboard.widgets.len();
        config.dashboard.add_widget(
            "img".into(),
            WidgetKind::MediaCard {
                asset_path: "x.png".into(),
                object_fit: MediaObjectFit::default(),
                overlay_text: None,
            },
        );
        let json = pack_to_json(&config);
        let (loaded, parts) = apply_pack_json(&UiConfig::default(), &json).unwrap();
        assert_eq!(parts, vec!["theme", "thanh bên", "Trang của tôi"]);
        assert_eq!(loaded.theme, config.theme);
        assert_eq!(loaded.sidebar.tab_labels, config.sidebar.tab_labels);
        assert!(loaded.sidebar.tab_icons.is_empty());
        assert_eq!(loaded.dashboard.widgets.len(), before);
        // bare theme file still works and leaves the layout alone
        let (t, parts) = apply_pack_json(&config, &theme_to_json(&config.theme)).unwrap();
        assert_eq!(parts, vec!["theme"]);
        assert_eq!(t.dashboard.widgets.len(), config.dashboard.widgets.len());
        assert_eq!(t.sidebar.tab_icons, config.sidebar.tab_icons);
        assert!(apply_pack_json(&config, r#"{"version": 99, "theme": {}}"#).is_err());
        assert!(apply_pack_json(&config, r#"{"sidebar": {"groups": 5}}"#).is_err());
    }

    #[test]
    fn new_tab_returns_to_its_default_section_in_saved_layouts() {
        let mut sidebar = SidebarConfig::default();
        sidebar.groups = default_sidebar_groups();
        sidebar.groups[0].tabs.retain(|t| *t != Tab::ThongBao);
        sidebar.sanitize();
        assert_eq!(sidebar.groups[0].tabs.first(), Some(&Tab::ThongBao));
    }

    #[test]
    fn theme_json_round_trips_and_rejects_foreign_files() {
        let mut theme = ThemeConfig::default();
        theme.primary_accent = HexColor::new(0x123456);
        assert_eq!(theme_from_json(&theme_to_json(&theme)).unwrap(), theme);
        let wrapped = format!("{{\"theme\": {}}}", theme_to_json(&theme));
        assert_eq!(theme_from_json(&wrapped).unwrap(), theme);
        let partial = theme_from_json(r##"{"app_background":"#ffffff","border_radius":999}"##).unwrap();
        assert_eq!(partial.app_background, HexColor::new(0xffffff));
        assert_eq!(partial.border_radius, 32.0);
        assert!(theme_from_json("{}").is_err());
        assert!(theme_from_json("nope").is_err());
        assert!(theme_from_json(r##"{"primary_accent":"red"}"##).is_err());
    }

    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("uit-client-{label}-{nonce}"))
    }

    #[test]
    fn missing_config_uses_defaults_and_round_trips() {
        let dir = temp_dir("config");
        let path = dir.join("ui_config.json");

        let loaded = load_from(&path).unwrap();
        assert!(!loaded.experimental_enabled);
        assert_eq!(loaded.theme.border_radius, 12.0);
        assert_eq!(loaded.dashboard.viewport_mode, ViewportMode::Locked);

        let mut modified = loaded;
        modified.experimental_enabled = true;
        modified.theme.primary_accent = HexColor::new(0x38bdf8);
        modified.dashboard.viewport_mode = ViewportMode::Unlocked;
        save_to(&path, &modified).unwrap();

        let reloaded = load_from(&path).unwrap();
        assert!(reloaded.experimental_enabled);
        assert_eq!(reloaded.theme.primary_accent, HexColor::new(0x38bdf8));
        assert_eq!(reloaded.dashboard.viewport_mode, ViewportMode::Unlocked);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn partial_json_deserializes_with_defaults() {
        let dir = temp_dir("partial");
        let path = dir.join("ui_config.json");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, r#"{"experimental_enabled": true}"#).unwrap();

        let loaded = load_from(&path).unwrap();
        assert!(loaded.experimental_enabled);
        assert_eq!(loaded.theme.font_family, "Be Vietnam Pro");
        assert!(!loaded.sidebar.groups.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hex_color_round_trips_and_computes_contrast() {
        let json = serde_json::to_string(&HexColor::new(0x0a627d)).unwrap();
        assert_eq!(json, "\"#0a627d\"");
        let parsed: HexColor = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, HexColor::new(0x0a627d));

        let same_contrast = HexColor::new(0x112233).contrast_ratio(HexColor::new(0x112233));
        assert!((same_contrast - 1.0).abs() < 0.01);
        let bw_contrast = HexColor::new(0xffffff).contrast_ratio(HexColor::new(0x000000));
        assert!(bw_contrast > 20.0);
    }

    #[test]
    fn asset_cache_copies_with_hashed_name_and_survives_source_deletion() {
        let dir = temp_dir("assets");
        let assets_dir = dir.join("custom_assets");
        std::fs::create_dir_all(&dir).unwrap();
        let source = dir.join("waifu.PNG");
        std::fs::write(&source, b"fake-png-bytes").unwrap();

        let relative = cache_asset_file_in(&source, &assets_dir).unwrap();
        assert!(relative.to_string_lossy().ends_with(".png"));

        // Deleting the original file must not break cached resolution.
        std::fs::remove_file(&source).unwrap();
        let resolved = resolve_cached_asset_in(&relative, &assets_dir).unwrap();
        assert_eq!(std::fs::read(&resolved).unwrap(), b"fake-png-bytes");

        // Missing cached file returns None without panicking.
        assert!(resolve_cached_asset_in(Path::new("does_not_exist.png"), &assets_dir).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sidebar_sanitize_protects_settings_and_recovers_orphaned_tabs() {
        let mut sidebar = SidebarConfig::default();
        sidebar.groups[0].tabs.push(Tab::CaiDat);
        sidebar.sanitize();
        assert!(
            sidebar
                .groups
                .iter()
                .all(|g| !g.tabs.contains(&Tab::CaiDat))
        );

        let first_id = sidebar.groups[0].id.clone();
        let first_tabs = sidebar.groups[0].tabs.clone();
        sidebar.delete_group(&first_id);
        let fallback = sidebar
            .groups
            .iter()
            .find(|g| g.id == FALLBACK_GROUP_ID)
            .expect("fallback group should be created");
        for tab in first_tabs {
            assert!(fallback.tabs.contains(&tab));
        }
    }

    #[test]
    fn canvas_rect_enforces_minimum_bounds() {
        let rect = CanvasRect {
            x: 10.0,
            y: 20.0,
            w: 0.0,
            h: -5.0,
        }
        .clamped();
        assert_eq!(rect.w, MIN_WIDGET_WIDTH);
        assert_eq!(rect.h, MIN_WIDGET_HEIGHT);
    }

    #[test]
    fn sidebar_group_create_rename_reorder_and_tab_move_work() {
        let mut sidebar = SidebarConfig::default();
        let new_id = sidebar.add_group("Yêu thích".to_owned());
        sidebar.rename_group(&new_id, "ƯU TIÊN".to_owned());
        assert_eq!(
            sidebar.groups.iter().find(|g| g.id == new_id).unwrap().label,
            "ƯU TIÊN"
        );

        sidebar.move_tab_to_group(Tab::BangDiem, &new_id, None);
        sidebar.move_tab_to_group(Tab::ThoiKhoaBieu, &new_id, Some(Tab::BangDiem));
        let fav = sidebar.groups.iter().find(|g| g.id == new_id).unwrap();
        assert_eq!(fav.tabs, vec![Tab::ThoiKhoaBieu, Tab::BangDiem]);

        // Settings tab cannot be moved into any group.
        sidebar.move_tab_to_group(Tab::CaiDat, &new_id, None);
        assert!(!sidebar.groups.iter().any(|g| g.tabs.contains(&Tab::CaiDat)));

        // Custom tab labels and icons ignore CaiDat.
        sidebar.rename_tab(Tab::TrangCuaToi, "Góc học tập".to_owned());
        sidebar.rename_tab(Tab::CaiDat, "Hacked".to_owned());
        assert_eq!(sidebar.display_label(Tab::TrangCuaToi), "Góc học tập");
        assert_eq!(sidebar.display_label(Tab::CaiDat), "Cài đặt");
    }

    #[test]
    fn dashboard_preserves_dual_coordinates_and_z_ordering() {
        let mut dash = CustomDashboardConfig::default();
        dash.create_starter_widgets();
        assert_eq!(dash.dynamic_grid_dimensions(), (6, 4));

        // Mutating canvas coords must not alter grid coords.
        let orig_grid = dash.widgets[0].grid;
        dash.widgets[0].canvas.x = 250.0;
        dash.widgets[0].canvas.w = 20.0; // below min
        dash.sanitize();
        assert_eq!(dash.widgets[0].grid, orig_grid);
        assert_eq!(dash.widgets[0].canvas.w, MIN_WIDGET_WIDTH);

        // Bring to front / send to back.
        let first_id = dash.widgets[0].id.clone();
        dash.bring_to_front(&first_id);
        let max_z = dash.widgets.iter().map(|w| w.z_index).max().unwrap();
        assert_eq!(dash.widgets[0].z_index, max_z);

        dash.send_to_back(&first_id);
        let min_z = dash.widgets.iter().map(|w| w.z_index).min().unwrap();
        assert_eq!(dash.widgets[0].z_index, min_z);
    }
}
