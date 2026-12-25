//! Swagger UI's release archive, under the name and with the interface that
//! the build script of `utoipa-swagger-ui` takes it from. The README beside
//! this crate says how to raise it.

/// The bytes of the ZIP.
pub const SWAGGER_UI_VENDORED: &[u8] = include_bytes!("../res/v5.36.0.zip");
