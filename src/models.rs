use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CanvasSpec {
    pub width: u32,
    pub height: u32,
    #[serde(default = "default_bg")]
    pub background: String,
    #[serde(default)]
    pub background_end: Option<String>,
    #[serde(default)]
    pub border_color: Option<String>,
    #[serde(default)]
    pub border_width: Option<f32>,
    #[serde(default)]
    pub corner_radius: Option<f32>,
    #[serde(default = "default_overlay_layer")]
    pub overlay_layer: String, // "over" | "under"
    #[serde(default = "default_overlay_fit")]
    pub overlay_fit: String, // "fill" | "cover" | "contain"
    #[serde(default = "default_opacity")]
    pub overlay_opacity: f32,
}

fn default_bg() -> String {
    "#FAF9F5".to_string()
}

fn default_overlay_layer() -> String {
    "over".to_string()
}

fn default_overlay_fit() -> String {
    "fill".to_string()
}

fn default_elem_id() -> String {
    uuid::Uuid::new_v4().to_string()[..8].to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoSlot {
    #[serde(default = "default_elem_id")]
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub rotation: f32,
    #[serde(default)]
    pub radius: f32,
    #[serde(default = "default_fit")]
    pub fit: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub frame_color: Option<String>,
    #[serde(default)]
    pub frame_width: Option<f32>,
}

fn default_fit() -> String {
    "cover".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextElement {
    #[serde(default = "default_elem_id")]
    pub id: String,
    pub text: String,
    pub x: f32,
    pub y: f32,
    #[serde(default = "default_text_size")]
    pub size: f32,
    #[serde(default = "default_text_color")]
    pub color: String,
    #[serde(default = "default_font")]
    pub font: String,
    #[serde(default = "default_align")]
    pub align: String,
    #[serde(default = "default_weight")]
    pub weight: String,
    #[serde(default)]
    pub letter_spacing: f32,
}

fn default_text_size() -> f32 {
    24.0
}

fn default_text_color() -> String {
    "#1A1918".to_string()
}
fn default_font() -> String {
    "system-ui, -apple-system, sans-serif".to_string()
}
fn default_align() -> String {
    "center".to_string()
}
fn default_weight() -> String {
    "600".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetPlacement {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(default = "default_opacity")]
    pub opacity: f32,
}

fn default_opacity() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSpec {
    #[serde(default = "default_export_format")]
    pub format: String,
    #[serde(default = "default_quality")]
    pub quality: f32,
    #[serde(default = "default_true")]
    pub gif_enabled: bool,
    #[serde(default = "default_gif_delay")]
    pub gif_delay_ms: u32,
    #[serde(default = "default_gif_width")]
    pub gif_width: u32,
}

fn default_export_format() -> String {
    "png".to_string()
}
fn default_quality() -> f32 {
    0.92
}
fn default_true() -> bool {
    true
}
fn default_gif_delay() -> u32 {
    550
}
fn default_gif_width() -> u32 {
    480
}

impl Default for ExportSpec {
    fn default() -> Self {
        Self {
            format: default_export_format(),
            quality: default_quality(),
            gif_enabled: true,
            gif_delay_ms: default_gif_delay(),
            gif_width: default_gif_width(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintLayoutSpec {
    #[serde(default = "default_paper_name")]
    pub paper_name: String,
    #[serde(default = "default_paper_w")]
    pub paper_width_mm: f32,
    #[serde(default = "default_paper_h")]
    pub paper_height_mm: f32,
    #[serde(default = "default_copies")]
    pub copies: u32,
    #[serde(default = "default_true")]
    pub show_qr: bool,
    #[serde(default = "default_qr_size")]
    pub qr_size_mm: f32,
    #[serde(default = "default_qr_x")]
    pub qr_x_mm: f32,
    #[serde(default = "default_qr_y")]
    pub qr_y_mm: f32,
    #[serde(default)]
    pub qr_position_mode: String, // "custom" | "bottom-right" | "bottom-center"
    #[serde(default = "default_print_bg")]
    pub background: String,
    #[serde(default = "default_footer_text")]
    pub footer_text: String,
    #[serde(default = "default_footer_color")]
    pub footer_color: String,
    #[serde(default)]
    pub footer_y_mm: Option<f32>,
    #[serde(default)]
    pub show_cut_guide: bool,
    #[serde(default = "default_true")]
    pub show_session_code: bool,
    #[serde(default = "default_margin_mm")]
    pub margin_mm: f32,
    #[serde(default = "default_gap_mm")]
    pub gap_mm: f32,
}

fn default_paper_name() -> String {
    "4R".to_string()
}
fn default_paper_w() -> f32 {
    101.6
}
fn default_paper_h() -> f32 {
    152.4
}
fn default_copies() -> u32 {
    1
}
fn default_qr_size() -> f32 {
    18.0
}
fn default_qr_x() -> f32 {
    78.0
}
fn default_qr_y() -> f32 {
    129.0
}
fn default_print_bg() -> String {
    "#FFFFFF".to_string()
}
fn default_footer_text() -> String {
    "Scan QR untuk unduh foto & GIF".to_string()
}
fn default_footer_color() -> String {
    "#3F3D39".to_string()
}
fn default_margin_mm() -> f32 {
    3.0
}
fn default_gap_mm() -> f32 {
    2.0
}

impl Default for PrintLayoutSpec {
    fn default() -> Self {
        Self {
            paper_name: default_paper_name(),
            paper_width_mm: default_paper_w(),
            paper_height_mm: default_paper_h(),
            copies: 1,
            show_qr: true,
            qr_size_mm: default_qr_size(),
            qr_x_mm: default_qr_x(),
            qr_y_mm: default_qr_y(),
            qr_position_mode: "bottom-right".to_string(),
            background: default_print_bg(),
            footer_text: default_footer_text(),
            footer_color: default_footer_color(),
            footer_y_mm: None,
            show_cut_guide: false,
            show_session_code: true,
            margin_mm: default_margin_mm(),
            gap_mm: default_gap_mm(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateSpec {
    pub canvas: CanvasSpec,
    pub slots: Vec<PhotoSlot>,
    #[serde(default)]
    pub texts: Vec<TextElement>,
    #[serde(default)]
    pub logo: Option<AssetPlacement>,
    #[serde(default)]
    pub export: ExportSpec,
    #[serde(default)]
    pub print: PrintLayoutSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateRecord {
    pub id: String,
    pub name: String,
    pub description: String,
    pub category: String,
    pub version: i64,
    pub is_default: bool,
    pub spec: TemplateSpec,
    pub overlay_file: Option<String>,
    pub logo_file: Option<String>,
    #[serde(default)]
    pub overlay_url: Option<String>,
    #[serde(default)]
    pub logo_url: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionFileRecord {
    pub filename: String,
    pub kind: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    #[serde(default)]
    pub seq_number: i64,
    pub gallery_token: String,
    pub gallery_url: String,
    pub event_name: String,
    pub template_id: Option<String>,
    pub template_name: String,
    pub template_version: i64,
    pub template_snapshot: Option<TemplateSpec>,
    pub status: String,
    pub filter_used: String,
    pub photo_count: i64,
    pub total_bytes: i64,
    pub has_gif: bool,
    pub has_print: bool,
    pub created_at: String,
    pub completed_at: Option<String>,
    pub expires_at: Option<String>,
    pub files: Vec<SessionFileRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicSessionMeta {
    pub gallery_token: String,
    pub event_name: String,
    pub template_name: String,
    pub filter_used: String,
    pub photo_count: i64,
    pub has_gif: bool,
    pub has_print: bool,
    pub created_at: String,
    pub expires_at: Option<String>,
    pub files: Vec<PublicFileInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicFileInfo {
    pub filename: String,
    pub kind: String,
    pub mime_type: String,
    pub size_bytes: i64,
    pub url: String,
    pub download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    pub public_base_url: String,
    pub default_event_name: String,
    pub default_countdown_sec: u32,
    pub retention_days: u32,
    pub gif_enabled_default: bool,
    pub auto_cleanup_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserPublic {
    pub id: String,
    pub username: String,
    pub role: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceTokenPublic {
    pub id: String,
    pub label: String,
    pub created_by: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub revoked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageStats {
    pub total_sessions: i64,
    pub ready_sessions: i64,
    pub pending_sessions: i64,
    pub total_templates: i64,
    pub total_files: i64,
    pub total_bytes_db: i64,
    pub sessions_disk_bytes: u64,
    pub templates_disk_bytes: u64,
    pub data_disk_bytes: u64,
}
