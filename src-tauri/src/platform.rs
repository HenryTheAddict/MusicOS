//! Resource paths are selected by the compiled platform, never a media/model file.
pub fn onnx_resource() -> &'static str {
    #[cfg(target_os = "macos")]
    {
        MACOS_ONNX_RESOURCE
    }
    #[cfg(target_os = "linux")]
    {
        "runtime/libonnxruntime.so.1.31.0"
    }
    #[cfg(target_os = "windows")]
    {
        "runtime/onnxruntime.dll"
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        "runtime/unavailable"
    }
}

#[cfg(any(target_os = "macos", test))]
const MACOS_ONNX_RESOURCE: &str = "../Frameworks/libonnxruntime.1.31.0.dylib";

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn runtime_path_matches_build_target() {
        let path = super::onnx_resource();
        assert!(path.starts_with("runtime/") || path.starts_with("../Frameworks/"));
        if cfg!(target_os = "linux") {
            assert!(path.ends_with(".so.1.31.0"));
        }
        if cfg!(target_os = "macos") {
            assert!(path.ends_with(".dylib"));
        }
    }

    #[test]
    fn macos_runtime_uses_the_framework_configured_for_signing() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.macos.conf.json")).unwrap();
        let runtime = Path::new(super::MACOS_ONNX_RESOURCE);
        let bundled = Path::new(config["bundle"]["macOS"]["frameworks"][0].as_str().unwrap());
        assert_eq!(runtime.parent(), Some(Path::new("../Frameworks")));
        assert_eq!(runtime.file_name(), bundled.file_name());
        assert!(Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(bundled)
            .is_file());
        assert!(config["bundle"]["resources"].is_null());
    }
}
