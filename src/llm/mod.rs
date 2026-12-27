mod client;
mod config;
mod discover;
mod router;

pub use config::{ApiKind, ModelEndpoint, ModelsConfig};
pub use discover::{
    detect_llama_cli, parse_host_port_from_base_url, scan_offline_llamacpp, LlamacppScanReport,
};
pub use router::{LlmRouter, LlmRouterResult};
