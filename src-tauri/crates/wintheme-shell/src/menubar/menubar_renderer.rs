use core::ffi::c_void;
use std::sync::Arc;

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1SolidColorBrush,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTextLayout,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_METRICS,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION,
    DIB_RGB_COLORS, HBITMAP, HDC,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, HICON, ULW_ALPHA};

use crate::dock::dock_renderer::blit_bgra_rect_bilinear;
use crate::taskbar_host::dock_icon_loader::{
    resolve_cached_hicon_bitmap, resolve_foreground_window_icon, DockIconBitmap,
};
use crate::taskbar_host::tray_proxy::TrayEntry;

use super::system_sensors::TopBarSensors;

#[derive(Clone)]
pub enum TopBarHitAction {
    SystemLogo,
    ActiveAppWindowMenu,
    RealMenuHeader(usize),
    TrayIcon(TrayEntry),
    StatusFlyout,
    WindowMinimize,
    WindowFullscreen,
    WindowClose,
}

#[derive(Clone)]
pub struct TopBarHitBox {
    pub left: i32,
    pub right: i32,
    pub action: TopBarHitAction,
}

pub struct RenderedMenuBar {
    pub hit_boxes: Vec<TopBarHitBox>,
    pub left_cluster_right: i32,
    pub status_cluster_left: i32,
    pub painted_pixels: usize,
}

#[derive(Clone, Copy)]
pub struct MenuBarRenderParams<'a> {
    pub hwnd: HWND,
    pub dst_x: i32,
    pub dst_y: i32,
    pub width: i32,
    pub height: i32,
    pub is_dark: bool,
    pub accent_colorref: u32,
    pub hover_x: Option<i32>,
    pub sensors: &'a TopBarSensors,
    pub app_icon: Option<&'a DockIconBitmap>,
    pub menu_titles: &'a [String],
    pub tray_items: &'a [TrayEntry],
    pub show_window_controls: bool,
    pub target_is_zoomed: bool,
}

pub struct MenuBarD2dResources {
    _d2d_factory: ID2D1Factory,
    dc_rt: ID2D1DCRenderTarget,
    dw_factory: IDWriteFactory,
    fmt_app: IDWriteTextFormat,
    fmt_menu: IDWriteTextFormat,
    fmt_status: IDWriteTextFormat,
    fmt_clock: IDWriteTextFormat,
}

impl MenuBarD2dResources {
    pub fn initialize() -> Option<Self> {
        let d2d_factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.ok()?;
        let rt_props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            ..Default::default()
        };
        let dc_rt = unsafe { d2d_factory.CreateDCRenderTarget(&rt_props) }.ok()?;
        unsafe {
            dc_rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        }

        let dw_factory: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.ok()?;
        let font_family = HSTRING::from("Segoe UI");
        let locale = HSTRING::from("en-US");

        let fmt_app = unsafe {
            dw_factory.CreateTextFormat(
                &font_family,
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                13.0,
                &locale,
            )
        }
        .ok()?;
        let fmt_menu = unsafe {
            dw_factory.CreateTextFormat(
                &font_family,
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                12.5,
                &locale,
            )
        }
        .ok()?;
        let fmt_status = unsafe {
            dw_factory.CreateTextFormat(
                &font_family,
                None,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                12.0,
                &locale,
            )
        }
        .ok()?;
        let fmt_clock = unsafe {
            dw_factory.CreateTextFormat(
                &font_family,
                None,
                DWRITE_FONT_WEIGHT_SEMI_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                windows::Win32::Graphics::DirectWrite::DWRITE_FONT_STRETCH_NORMAL,
                12.5,
                &locale,
            )
        }
        .ok()?;

        Some(Self {
            _d2d_factory: d2d_factory,
            dc_rt,
            dw_factory,
            fmt_app,
            fmt_menu,
            fmt_status,
            fmt_clock,
        })
    }

    pub fn render_and_present(&self, params: MenuBarRenderParams<'_>) -> RenderedMenuBar {
        let mut out = RenderedMenuBar {
            hit_boxes: Vec::new(),
            left_cluster_right: 84,
            status_cluster_left: (params.width - 140).max(320),
            painted_pixels: 0,
        };
        let Some((mem_dc, dib, old_bmp, bits_ptr, byte_len)) =
            create_premultiplied_dib(params.width, params.height)
        else {
            return out;
        };

        out = self.paint_into_dib(mem_dc, bits_ptr, byte_len, params);

        let pt_dst = POINT {
            x: params.dst_x,
            y: params.dst_y,
        };
        let size = SIZE {
            cx: params.width,
            cy: params.height,
        };
        let pt_src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(
                params.hwnd,
                None,
                Some(&pt_dst),
                Some(&size),
                mem_dc,
                Some(&pt_src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            let _ = SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(dib);
            let _ = DeleteDC(mem_dc);
        }
        out
    }

    pub(crate) fn paint_into_dib(
        &self,
        mem_dc: HDC,
        bits_ptr: *mut c_void,
        byte_len: usize,
        params: MenuBarRenderParams<'_>,
    ) -> RenderedMenuBar {
        let mut res = RenderedMenuBar {
            hit_boxes: Vec::new(),
            left_cluster_right: 84,
            status_cluster_left: (params.width - 140).max(320),
            painted_pixels: 0,
        };

        let bind_rect = RECT {
            left: 0,
            top: 0,
            right: params.width,
            bottom: params.height,
        };
        if unsafe { self.dc_rt.BindDC(mem_dc, &bind_rect) }.is_err() {
            return res;
        }

        let fg_primary = if params.is_dark {
            rgba(255, 255, 255, 0.98)
        } else {
            rgba(12, 18, 32, 0.96)
        };
        let fg_secondary = if params.is_dark {
            rgba(236, 242, 255, 0.90)
        } else {
            rgba(20, 30, 48, 0.88)
        };
        let hover_fill = if params.is_dark {
            rgba(255, 255, 255, 0.18)
        } else {
            rgba(15, 23, 42, 0.11)
        };
        let status_bg = if params.is_dark {
            rgba(255, 255, 255, 0.14)
        } else {
            rgba(255, 255, 255, 0.68)
        };
        let status_border = if params.is_dark {
            rgba(255, 255, 255, 0.24)
        } else {
            rgba(15, 23, 42, 0.16)
        };
        let hairline_col = if params.is_dark {
            rgba(255, 255, 255, 0.20)
        } else {
            rgba(15, 23, 42, 0.18)
        };
        let accent_col = readable_accent_for_bar(params.accent_colorref, params.is_dark);

        let app_label = truncate_app_name(&params.sensors.foreground_app);
        let app_layout = self.measure_layout(&self.fmt_app, &app_label);
        let mut menu_layouts: Vec<(usize, IDWriteTextLayout, f32, f32)> = Vec::new();
        for (idx, title) in params.menu_titles.iter().enumerate() {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(layout) = self.measure_layout(&self.fmt_menu, trimmed) {
                let (w, h) = layout_size(&layout);
                menu_layouts.push((idx, layout, w, h));
            }
        }

        let vol_label = params
            .sensors
            .volume_pct
            .map(|v| {
                if params.sensors.muted {
                    "Mute".to_string()
                } else {
                    format!("{v}%")
                }
            })
            .unwrap_or_default();
        let bat_label = params
            .sensors
            .battery_pct
            .map(|b| {
                if params.sensors.ac_connected {
                    format!("{b}%+")
                } else {
                    format!("{b}%")
                }
            })
            .unwrap_or_default();

        let vol_layout = (!vol_label.is_empty())
            .then(|| self.measure_layout(&self.fmt_status, &vol_label))
            .flatten();
        let bat_layout = (!bat_label.is_empty())
            .then(|| self.measure_layout(&self.fmt_status, &bat_label))
            .flatten();
        let clk_layout = self.measure_layout(&self.fmt_clock, &params.sensors.clock_hhmm);

        let (vol_w, vol_h) = vol_layout.as_ref().map(layout_size).unwrap_or((0.0, 14.0));
        let (bat_w, bat_h) = bat_layout.as_ref().map(layout_size).unwrap_or((0.0, 14.0));
        let (clk_w, clk_h) = clk_layout.as_ref().map(layout_size).unwrap_or((34.0, 14.0));

        let mut status_inner_w = clk_w + 18.0;
        if vol_layout.is_some() {
            status_inner_w += 16.0 + vol_w + 10.0;
        }
        if bat_layout.is_some() {
            status_inner_w += 18.0 + bat_w + 10.0;
        }
        let status_right = (params.width - 8) as f32;
        let status_left = (status_right - status_inner_w).max((params.width / 2 + 20) as f32);
        res.status_cluster_left = status_left.floor() as i32;

        unsafe {
            self.dc_rt.BeginDraw();
            self.dc_rt.Clear(Some(&D2D1_COLOR_F::default()));
        }

        let br_primary = self.brush(fg_primary);
        let br_secondary = self.brush(fg_secondary);
        let br_hover = self.brush(hover_fill);
        let br_status_bg = self.brush(status_bg);
        let br_status_border = self.brush(status_border);
        let br_hairline = self.brush(hairline_col);
        let br_accent = self.brush(accent_col);
        let br_muted = self.brush(rgba(239, 68, 68, 0.92));

        let hf = params.height as f32;

        if let Some(ref b) = br_hairline {
            let y_line = hf - 0.5;
            unsafe {
                self.dc_rt.DrawLine(
                    D2D_POINT_2F { x: 0.0, y: y_line },
                    D2D_POINT_2F {
                        x: params.width as f32,
                        y: y_line,
                    },
                    b,
                    1.0,
                    None,
                );
            }
        }

        // Brand / Start pill + 2x2 Liquid Glass Bento badge on left.
        let brand_rect = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: 6.0,
                top: 4.0,
                right: 34.0,
                bottom: hf - 4.0,
            },
            radiusX: 6.0,
            radiusY: 6.0,
        };
        let brand_hovered = params.hover_x.is_some_and(|hx| (6..=34).contains(&hx));
        if brand_hovered {
            if let Some(ref b) = br_hover {
                unsafe { self.dc_rt.FillRoundedRectangle(&brand_rect, b) };
            }
        }
        res.hit_boxes.push(TopBarHitBox {
            left: 6,
            right: 34,
            action: TopBarHitAction::SystemLogo,
        });
        if let (Some(ref bp), Some(ref ba)) = (&br_primary, &br_accent) {
            let cy = hf * 0.5;
            let cx = 20.0;
            let cells = [
                (cx - 5.2, cy - 5.2, true),
                (cx + 0.8, cy - 5.2, false),
                (cx - 5.2, cy + 0.8, false),
                (cx + 0.8, cy + 0.8, true),
            ];
            for (rx, ry, use_acc) in cells {
                let cell = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F {
                        left: rx,
                        top: ry,
                        right: rx + 4.4,
                        bottom: ry + 4.4,
                    },
                    radiusX: 1.2,
                    radiusY: 1.2,
                };
                unsafe {
                    self.dc_rt
                        .FillRoundedRectangle(&cell, if use_acc { ba } else { bp });
                }
            }
        }

        let mut cursor_x = 38.0f32;
        if params.show_window_controls {
            cursor_x = self.draw_window_control_cluster(
                cursor_x,
                hf,
                params.hover_x,
                params.target_is_zoomed,
                br_primary.as_ref(),
                br_status_bg.as_ref(),
                br_status_border.as_ref(),
                br_hairline.as_ref(),
                br_hover.as_ref(),
                &mut res.hit_boxes,
            );
        }
        let mut app_icon_x: Option<i32> = None;
        if let (Some(layout), Some(ref bp)) = (app_layout, &br_primary) {
            let (aw, ah) = layout_size(&layout);
            let app_left = cursor_x;
            let icon_pad = if params.app_icon.is_some() {
                app_icon_x = Some((app_left + 6.0).round() as i32);
                20.0
            } else {
                0.0
            };
            let text_x = app_left + 8.0 + icon_pad;
            let app_right = text_x + aw + 8.0;
            let app_hovered = params
                .hover_x
                .is_some_and(|hx| hx >= app_left.floor() as i32 && hx <= app_right.ceil() as i32);
            if app_hovered {
                if let Some(ref bh) = br_hover {
                    let rr = rounded_bar_pill(app_left, app_right, hf);
                    unsafe { self.dc_rt.FillRoundedRectangle(&rr, bh) };
                }
            }
            unsafe {
                self.dc_rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: text_x,
                        y: ((hf - ah) * 0.5 - 0.5).max(1.0),
                    },
                    &layout,
                    bp,
                    Default::default(),
                );
            }
            res.hit_boxes.push(TopBarHitBox {
                left: app_left.floor() as i32,
                right: app_right.ceil() as i32,
                action: TopBarHitAction::ActiveAppWindowMenu,
            });
            cursor_x = app_right + 2.0;
        }

        let max_menu_right = ((params.width as f32) * 0.64).min((res.status_cluster_left - 18) as f32);
        for &(idx, ref layout, mw, mh) in &menu_layouts {
            let item_left = cursor_x;
            let item_right = cursor_x + mw + 14.0;
            if item_right > max_menu_right {
                break;
            }
            let hovered = params
                .hover_x
                .is_some_and(|hx| hx >= item_left.floor() as i32 && hx <= item_right.ceil() as i32);
            if hovered {
                if let Some(ref bh) = br_hover {
                    let rr = rounded_bar_pill(item_left, item_right, hf);
                    unsafe { self.dc_rt.FillRoundedRectangle(&rr, bh) };
                }
            }
            let brush = if hovered { br_primary.as_ref() } else { br_secondary.as_ref() };
            if let Some(bs) = brush {
                unsafe {
                    self.dc_rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: item_left + 7.0,
                            y: ((hf - mh) * 0.5 - 0.5).max(1.0),
                        },
                        layout,
                        bs,
                        Default::default(),
                    );
                }
            }
            res.hit_boxes.push(TopBarHitBox {
                left: item_left.floor() as i32,
                right: item_right.ceil() as i32,
                action: TopBarHitAction::RealMenuHeader(idx),
            });
            cursor_x = item_right;
        }
        res.left_cluster_right = cursor_x.ceil() as i32;

        // Compute tray slots tightly anchored right next to the status cluster.
        let mut tray_cursor = (res.status_cluster_left - 14).max(res.left_cluster_right + 8);
        let mut tray_draws: Vec<(i32, Arc<DockIconBitmap>)> = Vec::new();
        for entry in params.tray_items.iter().rev() {
            if tray_cursor - 22 < res.left_cluster_right + 10 {
                break;
            }
            let Some(bmp) = resolve_tray_entry_bitmap(entry) else {
                continue;
            };
            let slot_left = tray_cursor - 22;
            let slot_right = slot_left + 20;
            if params
                .hover_x
                .is_some_and(|hx| hx >= slot_left && hx <= slot_right)
            {
                if let Some(ref bh) = br_hover {
                    let rr = rounded_bar_pill(slot_left as f32, slot_right as f32, hf);
                    unsafe { self.dc_rt.FillRoundedRectangle(&rr, bh) };
                }
            }
            tray_draws.push((slot_left, bmp));
            res.hit_boxes.push(TopBarHitBox {
                left: slot_left,
                right: slot_right,
                action: TopBarHitAction::TrayIcon(entry.clone()),
            });
            tray_cursor -= 24;
        }

        if !tray_draws.is_empty() {
            if let Some(ref bh) = br_hairline {
                let div_x = (res.status_cluster_left - 7) as f32;
                unsafe {
                    self.dc_rt.DrawLine(
                        D2D_POINT_2F { x: div_x, y: 7.0 },
                        D2D_POINT_2F {
                            x: div_x,
                            y: hf - 7.0,
                        },
                        bh,
                        1.0,
                        None,
                    );
                }
            }
        }

        // Right Status Capsule (Speaker + Optional Battery + Clock).
        let status_hovered = params
            .hover_x
            .is_some_and(|hx| hx >= res.status_cluster_left && hx <= status_right.ceil() as i32);
        res.hit_boxes.push(TopBarHitBox {
            left: res.status_cluster_left,
            right: status_right.ceil() as i32,
            action: TopBarHitAction::StatusFlyout,
        });
        let status_pill = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: status_left,
                top: 4.0,
                right: status_right,
                bottom: hf - 4.0,
            },
            radiusX: 10.0,
            radiusY: 10.0,
        };
        if let Some(ref b_bg) = if status_hovered { &br_hover } else { &br_status_bg } {
            unsafe { self.dc_rt.FillRoundedRectangle(&status_pill, b_bg) };
        }
        if let Some(ref b_bd) = br_status_border {
            unsafe { self.dc_rt.DrawRoundedRectangle(&status_pill, b_bd, 0.9, None) };
        }

        let mut sx = status_left + 10.0;
        let cy = hf * 0.5;
        if let Some(ref layout) = vol_layout {
            let speaker_brush = if params.sensors.muted {
                br_muted.as_ref().or(br_primary.as_ref())
            } else {
                br_primary.as_ref()
            };
            if let Some(sb) = speaker_brush {
                draw_speaker_glyph(&self.dc_rt, sb, sx, cy, params.sensors.muted);
                unsafe {
                    self.dc_rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: sx + 15.0,
                            y: ((hf - vol_h) * 0.5 - 0.5).max(1.0),
                        },
                        layout,
                        sb,
                        Default::default(),
                    );
                }
            }
            sx += 15.0 + vol_w + 10.0;
        }

        if let Some(ref layout) = bat_layout {
            if let Some(ref bp) = br_primary {
                draw_battery_glyph(
                    &self.dc_rt,
                    bp,
                    br_accent.as_ref(),
                    sx,
                    cy,
                    params.sensors.battery_pct.unwrap_or(100),
                    params.sensors.ac_connected,
                );
                unsafe {
                    self.dc_rt.DrawTextLayout(
                        D2D_POINT_2F {
                            x: sx + 19.0,
                            y: ((hf - bat_h) * 0.5 - 0.5).max(1.0),
                        },
                        layout,
                        bp,
                        Default::default(),
                    );
                }
            }
            sx += 19.0 + bat_w + 10.0;
        }

        if let (Some(ref layout), Some(ref bp)) = (&clk_layout, &br_primary) {
            unsafe {
                self.dc_rt.DrawTextLayout(
                    D2D_POINT_2F {
                        x: sx,
                        y: ((hf - clk_h) * 0.5 - 0.5).max(1.0),
                    },
                    layout,
                    bp,
                    Default::default(),
                );
            }
        }

        let _ = unsafe { self.dc_rt.EndDraw(None, None) };
        unsafe {
            let _ = GdiFlush();
        }

        if !bits_ptr.is_null() && byte_len == (params.width * params.height * 4) as usize {
            let dst_w = params.width as usize;
            let dst_h = params.height as usize;
            let slice = unsafe { core::slice::from_raw_parts_mut(bits_ptr.cast::<u8>(), byte_len) };

            if let (Some(ax), Some(app_bmp)) = (app_icon_x, params.app_icon) {
                blit_bgra_rect_bilinear(
                    slice,
                    dst_w,
                    dst_h,
                    ax,
                    (params.height - 16) / 2,
                    16,
                    app_bmp,
                );
            }
            for (slot_left, bmp) in tray_draws {
                blit_bgra_rect_bilinear(
                    slice,
                    dst_w,
                    dst_h,
                    slot_left + 2,
                    (params.height - 16) / 2,
                    16,
                    &bmp,
                );
            }
            res.painted_pixels = slice.chunks_exact(4).filter(|px| px[3] > 0).count();
        }

        res
    }

    fn brush(&self, color: D2D1_COLOR_F) -> Option<ID2D1SolidColorBrush> {
        unsafe { self.dc_rt.CreateSolidColorBrush(&color, None) }.ok()
    }

    fn measure_layout(&self, format: &IDWriteTextFormat, text: &str) -> Option<IDWriteTextLayout> {
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe { self.dw_factory.CreateTextLayout(&wide, format, 640.0, 28.0) }.ok()
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_window_control_cluster(
        &self,
        start_x: f32,
        hf: f32,
        hover_x: Option<i32>,
        target_is_zoomed: bool,
        br_primary: Option<&ID2D1SolidColorBrush>,
        br_status_bg: Option<&ID2D1SolidColorBrush>,
        br_status_border: Option<&ID2D1SolidColorBrush>,
        br_hairline: Option<&ID2D1SolidColorBrush>,
        br_hover: Option<&ID2D1SolidColorBrush>,
        hit_boxes: &mut Vec<TopBarHitBox>,
    ) -> f32 {
        let br_amber_hover = self.brush(rgba(254, 188, 46, 0.34));
        let br_green_hover = self.brush(rgba(40, 200, 64, 0.34));
        let br_red_hover = self.brush(rgba(239, 68, 68, 0.88));
        let br_white = self.brush(rgba(255, 255, 255, 0.98));

        let x0 = start_x.round() as i32;
        let buttons = [
            (x0, x0 + 20, TopBarHitAction::WindowMinimize, 1u8),
            (x0 + 23, x0 + 43, TopBarHitAction::WindowFullscreen, 2u8),
            (x0 + 46, x0 + 66, TopBarHitAction::WindowClose, 3u8),
        ];
        let cy = hf * 0.5;

        for (left, right, action, kind) in buttons {
            let hovered = hover_x.is_some_and(|hx| hx >= left && hx <= right);
            let pill = rounded_bar_pill(left as f32, right as f32, hf);
            if hovered {
                let bg_brush = match kind {
                    1 => br_amber_hover.as_ref().or(br_hover),
                    2 => br_green_hover.as_ref().or(br_hover),
                    _ => br_red_hover.as_ref().or(br_hover),
                };
                if let Some(bg) = bg_brush {
                    unsafe { self.dc_rt.FillRoundedRectangle(&pill, bg) };
                }
            } else {
                if let Some(idle_bg) = br_status_bg {
                    unsafe { self.dc_rt.FillRoundedRectangle(&pill, idle_bg) };
                }
                if let Some(bd) = br_status_border {
                    unsafe { self.dc_rt.DrawRoundedRectangle(&pill, bd, 0.8, None) };
                }
            }

            let icon_brush = if hovered && kind == 3 {
                br_white.as_ref().or(br_primary)
            } else {
                br_primary
            };
            if let Some(ib) = icon_brush {
                let cx = ((left + right) as f32) * 0.5;
                draw_window_ctrl_glyph(&self.dc_rt, ib, cx, cy, kind, target_is_zoomed);
            }
            hit_boxes.push(TopBarHitBox { left, right, action });
        }

        let div_x = start_x + 71.0;
        if let Some(bh) = br_hairline {
            unsafe {
                self.dc_rt.DrawLine(
                    D2D_POINT_2F { x: div_x, y: 7.0 },
                    D2D_POINT_2F {
                        x: div_x,
                        y: hf - 7.0,
                    },
                    bh,
                    1.0,
                    None,
                );
            }
        }
        start_x + 75.0
    }
}

fn draw_window_ctrl_glyph(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    cx: f32,
    cy: f32,
    kind: u8,
    zoomed: bool,
) {
    unsafe {
        match kind {
            1 => {
                rt.DrawLine(
                    D2D_POINT_2F { x: cx - 4.0, y: cy },
                    D2D_POINT_2F { x: cx + 4.0, y: cy },
                    brush,
                    1.35,
                    None,
                );
            }
            2 => {
                if zoomed {
                    rt.DrawLine(D2D_POINT_2F { x: cx - 4.0, y: cy + 4.0 }, D2D_POINT_2F { x: cx - 1.2, y: cy + 1.2 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx - 4.0, y: cy + 1.2 }, D2D_POINT_2F { x: cx - 1.2, y: cy + 1.2 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx - 1.2, y: cy + 4.0 }, D2D_POINT_2F { x: cx - 1.2, y: cy + 1.2 }, brush, 1.25, None);

                    rt.DrawLine(D2D_POINT_2F { x: cx + 4.0, y: cy - 4.0 }, D2D_POINT_2F { x: cx + 1.2, y: cy - 1.2 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx + 1.2, y: cy - 4.0 }, D2D_POINT_2F { x: cx + 1.2, y: cy - 1.2 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx + 4.0, y: cy - 1.2 }, D2D_POINT_2F { x: cx + 1.2, y: cy - 1.2 }, brush, 1.25, None);
                } else {
                    rt.DrawLine(D2D_POINT_2F { x: cx - 3.6, y: cy + 3.6 }, D2D_POINT_2F { x: cx + 3.6, y: cy - 3.6 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx + 0.4, y: cy - 3.6 }, D2D_POINT_2F { x: cx + 3.6, y: cy - 3.6 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx + 3.6, y: cy - 3.6 }, D2D_POINT_2F { x: cx + 3.6, y: cy - 0.4 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx - 3.6, y: cy + 0.4 }, D2D_POINT_2F { x: cx - 3.6, y: cy + 3.6 }, brush, 1.25, None);
                    rt.DrawLine(D2D_POINT_2F { x: cx - 3.6, y: cy + 3.6 }, D2D_POINT_2F { x: cx - 0.4, y: cy + 3.6 }, brush, 1.25, None);
                }
            }
            _ => {
                rt.DrawLine(D2D_POINT_2F { x: cx - 3.6, y: cy - 3.6 }, D2D_POINT_2F { x: cx + 3.6, y: cy + 3.6 }, brush, 1.35, None);
                rt.DrawLine(D2D_POINT_2F { x: cx + 3.6, y: cy - 3.6 }, D2D_POINT_2F { x: cx - 3.6, y: cy + 3.6 }, brush, 1.35, None);
            }
        }
    }
}

pub(crate) fn create_premultiplied_dib(
    width: i32,
    height: i32,
) -> Option<(HDC, HBITMAP, windows::Win32::Graphics::Gdi::HGDIOBJ, *mut c_void, usize)> {
    let mem_dc = unsafe { CreateCompatibleDC(None) };
    if mem_dc.is_invalid() {
        return None;
    }
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: core::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits_ptr: *mut c_void = core::ptr::null_mut();
    let Ok(dib) =
        (unsafe { CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0) })
    else {
        unsafe {
            let _ = DeleteDC(mem_dc);
        }
        return None;
    };
    if bits_ptr.is_null() {
        unsafe {
            let _ = DeleteObject(dib);
            let _ = DeleteDC(mem_dc);
        }
        return None;
    }
    let byte_len = (width * height * 4) as usize;
    unsafe {
        core::ptr::write_bytes(bits_ptr.cast::<u8>(), 0, byte_len);
    }
    let old_bmp = unsafe { SelectObject(mem_dc, dib) };
    Some((mem_dc, dib, old_bmp, bits_ptr, byte_len))
}

fn layout_size(layout: &IDWriteTextLayout) -> (f32, f32) {
    let mut metrics = DWRITE_TEXT_METRICS::default();
    if unsafe { layout.GetMetrics(&mut metrics) }.is_ok() {
        (metrics.widthIncludingTrailingWhitespace.max(1.0), metrics.height.max(12.0))
    } else {
        (36.0, 14.0)
    }
}

fn rounded_bar_pill(left: f32, right: f32, bar_h: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left,
            top: 4.0,
            right,
            bottom: bar_h - 4.0,
        },
        radiusX: 6.0,
        radiusY: 6.0,
    }
}

fn draw_speaker_glyph(
    rt: &ID2D1DCRenderTarget,
    brush: &ID2D1SolidColorBrush,
    x: f32,
    cy: f32,
    muted: bool,
) {
    let body = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x,
            top: cy - 2.5,
            right: x + 3.5,
            bottom: cy + 2.5,
        },
        radiusX: 0.8,
        radiusY: 0.8,
    };
    unsafe {
        rt.FillRoundedRectangle(&body, brush);
        rt.DrawLine(
            D2D_POINT_2F {
                x: x + 3.0,
                y: cy - 2.0,
            },
            D2D_POINT_2F {
                x: x + 6.5,
                y: cy - 4.5,
            },
            brush,
            1.4,
            None,
        );
        rt.DrawLine(
            D2D_POINT_2F {
                x: x + 6.5,
                y: cy - 4.5,
            },
            D2D_POINT_2F {
                x: x + 6.5,
                y: cy + 4.5,
            },
            brush,
            1.4,
            None,
        );
        rt.DrawLine(
            D2D_POINT_2F {
                x: x + 6.5,
                y: cy + 4.5,
            },
            D2D_POINT_2F {
                x: x + 3.0,
                y: cy + 2.0,
            },
            brush,
            1.4,
            None,
        );
        if muted {
            rt.DrawLine(
                D2D_POINT_2F {
                    x: x + 8.5,
                    y: cy - 2.8,
                },
                D2D_POINT_2F {
                    x: x + 12.2,
                    y: cy + 2.8,
                },
                brush,
                1.4,
                None,
            );
        } else {
            rt.DrawLine(
                D2D_POINT_2F {
                    x: x + 9.0,
                    y: cy - 2.2,
                },
                D2D_POINT_2F {
                    x: x + 9.0,
                    y: cy + 2.2,
                },
                brush,
                1.3,
                None,
            );
            rt.DrawLine(
                D2D_POINT_2F {
                    x: x + 11.4,
                    y: cy - 3.8,
                },
                D2D_POINT_2F {
                    x: x + 11.4,
                    y: cy + 3.8,
                },
                brush,
                1.3,
                None,
            );
        }
    }
}

fn draw_battery_glyph(
    rt: &ID2D1DCRenderTarget,
    stroke: &ID2D1SolidColorBrush,
    accent: Option<&ID2D1SolidColorBrush>,
    x: f32,
    cy: f32,
    pct: u8,
    charging: bool,
) {
    let shell = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x,
            top: cy - 4.0,
            right: x + 13.5,
            bottom: cy + 4.0,
        },
        radiusX: 2.0,
        radiusY: 2.0,
    };
    let cap = D2D_RECT_F {
        left: x + 14.2,
        top: cy - 1.8,
        right: x + 15.6,
        bottom: cy + 1.8,
    };
    let fill_ratio = (f32::from(pct.min(100)) / 100.0).max(0.08);
    let inner_w = 10.5 * fill_ratio;
    let inner = D2D1_ROUNDED_RECT {
        rect: D2D_RECT_F {
            left: x + 1.5,
            top: cy - 2.5,
            right: x + 1.5 + inner_w,
            bottom: cy + 2.5,
        },
        radiusX: 1.0,
        radiusY: 1.0,
    };
    let fill_brush = if charging { accent.unwrap_or(stroke) } else { stroke };
    unsafe {
        rt.DrawRoundedRectangle(&shell, stroke, 1.1, None);
        rt.FillRectangle(&cap, stroke);
        rt.FillRoundedRectangle(&inner, fill_brush);
    }
    let _ = D2D_SIZE_F { width: 0.0, height: 0.0 };
    let _ = PCWSTR::null();
}

#[inline]
fn rgba(r: u8, g: u8, b: u8, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a,
    }
}

#[inline]
fn colorref_to_d2d(c: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: f32::from((c & 0xFF) as u8) / 255.0,
        g: f32::from(((c >> 8) & 0xFF) as u8) / 255.0,
        b: f32::from(((c >> 16) & 0xFF) as u8) / 255.0,
        a,
    }
}

fn readable_accent_for_bar(colorref: u32, light_ink: bool) -> D2D1_COLOR_F {
    let mut c = colorref_to_d2d(colorref, 0.96);
    let luma = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    if light_ink && luma < 0.36 {
        let boost = ((0.42 - luma) / (1.0 - luma).max(0.05)).clamp(0.0, 0.75);
        c.r += (1.0 - c.r) * boost;
        c.g += (1.0 - c.g) * boost;
        c.b += (1.0 - c.b) * boost;
    } else if !light_ink && luma > 0.68 {
        c.r *= 0.62;
        c.g *= 0.62;
        c.b *= 0.62;
    }
    c
}

fn resolve_tray_entry_bitmap(entry: &TrayEntry) -> Option<Arc<DockIconBitmap>> {
    if entry.hicon != 0 {
        let hicon = HICON(entry.hicon as *mut c_void);
        let cache_key = format!("tray:{}:{}:{}", entry.target_hwnd, entry.uid, entry.icon_seq);
        if let Some(bmp) = resolve_cached_hicon_bitmap(&cache_key, hicon) {
            return Some(bmp);
        }
    }
    if entry.target_hwnd != 0 {
        return resolve_foreground_window_icon(HWND(entry.target_hwnd as *mut c_void));
    }
    None
}

fn truncate_app_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return "Desktop".to_string();
    }
    let mut chars = trimmed.chars();
    let collected: String = chars.by_ref().take(20).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
