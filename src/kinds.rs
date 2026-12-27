//! 副檔名 → 素材類型。不在表內的檔案不登錄。

pub const KINDS: &[&str] = &["image", "video", "audio", "design", "font", "model3d"];

/// 相機 RAW：取內嵌的 JPEG 預覽圖。
pub const RAW: &[&str] = &[
    "arw", "cr2", "cr3", "nef", "nrw", "dng", "raf", "orf", "rw2", "pef", "srw",
];

pub fn kind_of(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "jpg" | "jpeg" | "jfif" | "png" | "webp" | "gif" | "bmp" | "tif" | "tiff" | "avif"
        | "heic" | "heif" | "ico" | "tga" | "hdr" | "exr" | "qoi" | "dds" | "svg" | "jxl" => "image",
        e if RAW.contains(&e) => "image",
        // .ts 會跟 TypeScript 原始碼混淆，不收
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "m4v" | "mts" | "m2ts" | "wmv" | "flv" | "mpg"
        | "mpeg" | "mxf" | "3gp" => "video",
        "mp3" | "wav" | "flac" | "aac" | "m4a" | "ogg" | "opus" | "aif" | "aiff" | "wma" => "audio",
        "psd" | "psb" | "ai" | "eps" | "pdf" | "indd" | "xd" | "fig" | "sketch" | "afdesign"
        | "afphoto" | "afpub" | "clip" | "kra" | "xcf" | "procreate" | "aep" | "prproj" => "design",
        "ttf" | "otf" | "ttc" | "woff" | "woff2" => "font",
        "obj" | "fbx" | "gltf" | "glb" | "blend" | "stl" | "3ds" | "dae" | "usd" | "usdz" | "usdc"
        | "ply" | "abc" | "max" | "c4d" | "ma" | "mb" | "ztl" | "spp" | "sbsar" => "model3d",
        _ => return None,
    })
}

/// 瀏覽器能直接顯示原檔的圖片格式；其他格式的大圖預覽由伺服器轉檔。
pub fn browser_can_show(ext: &str) -> bool {
    matches!(
        ext,
        "jpg" | "jpeg" | "jfif" | "png" | "webp" | "gif" | "bmp" | "avif" | "svg" | "ico"
    )
}

pub fn ext_of(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => ext.to_lowercase(),
        _ => String::new(),
    }
}
