use crate::hck::modules::ModuleId;
use crate::renderer::pipelines::lightmap::LightmapInfo;

pub const ID: ModuleId = ModuleId::FullBright;
pub const NAME: &'static str = "FullBright";
pub const DESC: &'static str = "Removes darkness from the world lightmap.";

pub(super) fn on_lightmap(info: &mut LightmapInfo) {
    info.night_vision_color[3] = 1.0;
}
