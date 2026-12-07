//! Eqo Legato — masaüstü uygulaması.
//!
//! Kullanım: `eqo-legato [dosya]` (dosya isteğe bağlı; pencereye sürüklenebilir de).

// Windows'ta sürüm derlemesinde arkada konsol penceresi açılmasın.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod export_job;
mod i18n;
mod intro;
mod preview;
mod sound;
mod theme;
mod widgets;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use eframe::{egui, egui_wgpu, wgpu};
use legato_render::Gpu;

/// Pencere ve görev çubuğu simgesi: mor sol anahtarı (programa gömülü).
fn window_icon() -> egui::IconData {
    const PNG: &[u8] = include_bytes!("../../../assets/icon/eqo-legato-256.png");
    image::load_from_memory_with_format(PNG, image::ImageFormat::Png)
        .map(|img| {
            let rgba = img.to_rgba8();
            let (width, height) = rgba.dimensions();
            egui::IconData { rgba: rgba.into_raw(), width, height }
        })
        .unwrap_or_default()
}

fn wgpu_options() -> egui_wgpu::WgpuConfiguration {
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    // Hata ayıklama katmanları kapalı: bazı eski sürücüler bu eklentileri bildirip
    // fonksiyonlarını sağlamıyor ve çöküyor (bkz. legato-render/src/gpu.rs).
    setup.instance_descriptor.flags = if std::env::var_os("EQO_LEGATO_GPU_DEBUG").is_some() {
        wgpu::InstanceFlags::debugging()
    } else {
        wgpu::InstanceFlags::empty()
    };
    // Windows'ta DX12'yi, diğerlerinde Vulkan/Metal'i öne al; pencereyle uyumlu olmalı.
    setup.native_adapter_selector = Some(Arc::new(|adapters, surface| {
        adapters
            .iter()
            .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
            .min_by_key(|a| {
                let info = a.get_info();
                let discrete = u8::from(info.device_type != wgpu::DeviceType::DiscreteGpu);
                (Gpu::backend_rank(info.backend), discrete)
            })
            .cloned()
            .ok_or_else(|| "pencereyle uyumlu bir ekran kartı bulunamadı".to_owned())
    }));
    setup.device_descriptor = Arc::new(|adapter| wgpu::DeviceDescriptor {
        label: Some("eqo-legato"),
        required_limits: Gpu::required_limits(adapter),
        ..Default::default()
    });
    egui_wgpu::WgpuConfiguration { wgpu_setup: egui_wgpu::WgpuSetup::CreateNew(setup), ..Default::default() }
}

fn main() -> ExitCode {
    let initial: Option<PathBuf> = std::env::args_os().nth(1).map(PathBuf::from);

    let options = eframe::NativeOptions {
        // Pencere önce Echo Masterworks açılışı için küçük, çerçevesiz, ekranın ortasında 16:9 (640×360)
        // açılır; açılış bitince uygulama penceresine büyür (çerçeve, ekranı kaplama, en küçük boyut
        // 960×600: bkz. app.rs open_main_window).
        viewport: egui::ViewportBuilder::default()
            .with_title("Eqo Legato")
            .with_inner_size([640.0, 360.0])
            .with_decorations(false)
            .with_resizable(false)
            .with_drag_and_drop(true)
            .with_icon(window_icon()),
        centered: true,
        renderer: eframe::Renderer::Wgpu,
        wgpu_options: wgpu_options(),
        ..Default::default()
    };

    let result = eframe::run_native(
        "Eqo Legato",
        options,
        Box::new(move |cc| {
            crate::theme::apply(&cc.egui_ctx);
            let render_state = cc.wgpu_render_state.clone().ok_or("ekran kartı (wgpu) başlatılamadı")?;
            Ok(Box::new(app::EqoLegatoApp::new(&cc.egui_ctx, render_state, initial)))
        }),
    );

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let message = format!("Eqo Legato başlatılamadı:\n\n{e}");
            eprintln!("{message}");
            rfd::MessageDialog::new()
                .set_title("Eqo Legato")
                .set_description(message)
                .set_level(rfd::MessageLevel::Error)
                .show();
            ExitCode::FAILURE
        }
    }
}
