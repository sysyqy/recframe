//! 摄像头画中画的平台无关布局与像素合成。
//!
//! 这里只处理位置、缩放、镜像和 BGRA 帧合成；设备枚举、IMFSourceReader 采集和录制线程接入
//! 属于 Windows 平台层。当前录制线程尚未调用本模块，因此成片画中画仍是未完成项。

use crate::settings::{CameraCorner, Settings};

const PIP_PADDING: u32 = 16;
const PIP_MIN_SIZE: u32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PipLayout {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

pub fn camera_pip_layout(
    output_w: u32,
    output_h: u32,
    camera_w: u32,
    camera_h: u32,
    settings: &Settings,
) -> Option<PipLayout> {
    if !settings.camera_enabled || output_w == 0 || output_h == 0 || camera_w == 0 || camera_h == 0 {
        return None;
    }

    let scale = settings.camera_scale.clamp(50, 200);
    let base_w = (output_w / 4).max(PIP_MIN_SIZE);
    let max_w = (output_w / 2).max(PIP_MIN_SIZE);
    let max_h = (output_h / 2).max(PIP_MIN_SIZE);
    let mut w = (base_w * scale / 100).clamp(PIP_MIN_SIZE, max_w);
    let mut h = w * camera_h / camera_w;
    if h > max_h {
        h = max_h;
        w = h * camera_w / camera_h;
    }
    w = w.max(PIP_MIN_SIZE);
    h = h.max(PIP_MIN_SIZE);

    let pad = PIP_PADDING.min(output_w / 4).min(output_h / 4);
    let x = match settings.camera_corner {
        CameraCorner::TopLeft | CameraCorner::BottomLeft => pad,
        CameraCorner::TopRight | CameraCorner::BottomRight => output_w.saturating_sub(w + pad),
    };
    let y = match settings.camera_corner {
        CameraCorner::TopLeft | CameraCorner::TopRight => pad,
        CameraCorner::BottomLeft | CameraCorner::BottomRight => output_h.saturating_sub(h + pad),
    };

    Some(PipLayout { x, y, w, h })
}

/// 把摄像头 BGRA/RGBA 帧最近邻缩放到画中画矩形；`mirror` 只翻转水平方向。
pub fn composite_pip(
    dst: &mut [u32],
    dst_w: u32,
    dst_h: u32,
    src: &[u32],
    src_w: u32,
    src_h: u32,
    layout: &PipLayout,
    mirror: bool,
) {
    if dst_w == 0 || dst_h == 0 || src_w == 0 || src_h == 0 {
        return;
    }
    for dy in 0..layout.h {
        let sy = (dy * src_h / layout.h).min(src_h - 1);
        for dx in 0..layout.w {
            let sx = if mirror {
                src_w - 1 - (dx * src_w / layout.w).min(src_w - 1)
            } else {
                (dx * src_w / layout.w).min(src_w - 1)
            };
            let x = layout.x + dx;
            let y = layout.y + dy;
            if x >= dst_w || y >= dst_h {
                continue;
            }
            let Some(pixel) = src.get((sy * src_w + sx) as usize) else { continue };
            dst[(y * dst_w + x) as usize] = *pixel;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    fn settings(corner: CameraCorner, scale: u32, mirror: bool) -> Settings {
        let mut s = Settings::default();
        s.camera_enabled = true;
        s.camera_corner = corner;
        s.camera_scale = scale;
        s.camera_mirror = mirror;
        s
    }

    #[test]
    fn disabled_or_empty_frame_has_no_layout() {
        let mut s = Settings::default();
        assert!(camera_pip_layout(1920, 1080, 640, 480, &s).is_none());
        s.camera_enabled = true;
        assert!(camera_pip_layout(1920, 1080, 0, 480, &s).is_none());
    }

    #[test]
    fn corners_place_rectangle_inside_output() {
        let out_w = 1920;
        let out_h = 1080;
        for corner in [CameraCorner::TopLeft, CameraCorner::TopRight, CameraCorner::BottomLeft, CameraCorner::BottomRight] {
            let layout = camera_pip_layout(out_w, out_h, 640, 480, &settings(corner, 100, false)).unwrap();
            assert!(layout.x + layout.w <= out_w);
            assert!(layout.y + layout.h <= out_h);
            match corner {
                CameraCorner::TopLeft => { assert_eq!(layout.x, 16); assert_eq!(layout.y, 16); }
                CameraCorner::TopRight => assert_eq!(layout.x, out_w - layout.w - 16),
                CameraCorner::BottomLeft => assert_eq!(layout.y, out_h - layout.h - 16),
                CameraCorner::BottomRight => {
                    assert_eq!(layout.x, out_w - layout.w - 16);
                    assert_eq!(layout.y, out_h - layout.h - 16);
                }
            }
        }
    }

    #[test]
    fn mirror_swaps_horizontal_edge_pixels() {
        let src = [10u32, 20, 30, 40];
        let layout = PipLayout { x: 0, y: 0, w: 4, h: 1 };
        let mut dst = [0u32; 4];
        composite_pip(&mut dst, 4, 1, &src, 4, 1, &layout, true);
        assert_eq!(dst, [40, 30, 20, 10]);
        composite_pip(&mut dst, 4, 1, &src, 4, 1, &layout, false);
        assert_eq!(dst, src);
    }

    #[test]
    fn scale_changes_pip_size_without_leaving_output() {
        let small = camera_pip_layout(1920, 1080, 640, 480, &settings(CameraCorner::TopLeft, 50, false)).unwrap();
        let large = camera_pip_layout(1920, 1080, 640, 480, &settings(CameraCorner::TopLeft, 200, false)).unwrap();
        assert!(large.w > small.w);
        assert!(large.h > small.h);
        assert!(large.x + large.w <= 1920);
        assert!(large.y + large.h <= 1080);
    }
}
