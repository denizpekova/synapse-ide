use gpui::{svg, px, AssetSource, Result, Rgba, SharedString, Svg, Styled};
use std::borrow::Cow;

pub struct SynapseAssets;

impl AssetSource for SynapseAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icons/panel-left.svg" => Some(include_bytes!("../../assets/icons/panel-left.svg")),
            "icons/panel-right.svg" => Some(include_bytes!("../../assets/icons/panel-right.svg")),
            "icons/arrow-left.svg" => Some(include_bytes!("../../assets/icons/arrow-left.svg")),
            "icons/arrow-right.svg" => Some(include_bytes!("../../assets/icons/arrow-right.svg")),
            "icons/ellipsis.svg" => Some(include_bytes!("../../assets/icons/ellipsis.svg")),
            "icons/minus.svg" => Some(include_bytes!("../../assets/icons/minus.svg")),
            "icons/square.svg" => Some(include_bytes!("../../assets/icons/square.svg")),
            "icons/x.svg" => Some(include_bytes!("../../assets/icons/x.svg")),
            "icons/plus.svg" => Some(include_bytes!("../../assets/icons/plus.svg")),
            "icons/search.svg" => Some(include_bytes!("../../assets/icons/search.svg")),
            "icons/git-pull-request.svg" => {
                Some(include_bytes!("../../assets/icons/git-pull-request.svg"))
            }
            "icons/git-branch.svg" => Some(include_bytes!("../../assets/icons/git-branch.svg")),
            "icons/workflow.svg" => Some(include_bytes!("../../assets/icons/workflow.svg")),
            "icons/users.svg" => Some(include_bytes!("../../assets/icons/users.svg")),
            "icons/settings.svg" => Some(include_bytes!("../../assets/icons/settings.svg")),
            "icons/monitor.svg" => Some(include_bytes!("../../assets/icons/monitor.svg")),
            "icons/folder.svg" => Some(include_bytes!("../../assets/icons/folder.svg")),
            "icons/shield.svg" => Some(include_bytes!("../../assets/icons/shield.svg")),
            "icons/arrow-up.svg" => Some(include_bytes!("../../assets/icons/arrow-up.svg")),
            "icons/arrow-down.svg" => Some(include_bytes!("../../assets/icons/arrow-down.svg")),
            "icons/refresh-cw.svg" => Some(include_bytes!("../../assets/icons/refresh-cw.svg")),
            "icons/check.svg" => Some(include_bytes!("../../assets/icons/check.svg")),
            "icons/chevron-down.svg" => Some(include_bytes!("../../assets/icons/chevron-down.svg")),
            "icons/image.svg" => Some(include_bytes!("../../assets/icons/image.svg")),
            "icons/file-text.svg" => Some(include_bytes!("../../assets/icons/file-text.svg")),
            "icons/copy.svg" => Some(include_bytes!("../../assets/icons/copy.svg")),
            "icons/openai.svg" => Some(include_bytes!("../../assets/icons/openai.svg")),
            "icons/claude.svg" => Some(include_bytes!("../../assets/icons/claude.svg")),
            "icons/antigravity.svg" => Some(include_bytes!("../../assets/icons/antigravity.svg")),
            "icons/sparkles.svg" => Some(include_bytes!("../../assets/icons/sparkles.svg")),
            "icons/zap.svg" => Some(include_bytes!("../../assets/icons/zap.svg")),
            "icons/rotate-ccw.svg" => Some(include_bytes!("../../assets/icons/rotate-ccw.svg")),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

pub fn lucide(name: &'static str, size_px: f32, color: Rgba) -> Svg {
    svg()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size_px))
        .text_color(color)
}
