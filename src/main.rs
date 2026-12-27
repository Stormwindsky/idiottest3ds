// SPDX-License-Identifier: MIT-0 OR 0BSD
#![forbid(unsafe_code)]
mod convert;
mod pack;
mod tools;

use eframe::egui;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};

const KNOWN_SHA256: &str = "7a1fa1d25589a7acd188236a58857c67175f0a1c31fcde92711ad65abbf74d6b";
const NOTICE: &str = "The Idiot Test was created by Ryan Curtis, all rights reserved. This is an UNOFFICIAL 3DS \
port. It is not a horror game, but it contains some mildly rude words such as \"idiot\". The game is NOT free \
or open source. Only the porting software, created by Stormwindsky, is under MIT-0 / 0BSD; banner.png and \
banner.wav are CC0 1.0. Do not share the built .cia/.3ds files without Ryan Curtis' permission.";

fn process(swf: &Path, log: &dyn Fn(String)) -> Result<(), String> {
    if !swf.extension().is_some_and(|e| e.eq_ignore_ascii_case("swf")) {
        return Err("Please choose a .swf file.".into());
    }
    let bytes = std::fs::read(swf).map_err(|e| e.to_string())?;
    let hash: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if hash != KNOWN_SHA256 {
        log("Note: this is not the exact SWF the port was made with; results may differ.".into());
    }
    let game = convert::convert(&bytes, log)?;
    let dir = std::env::current_dir().map_err(|e| e.to_string())?.join("build_3ds");
    pack::write_project(&dir, &game)?;
    log(format!("Game data written to {}", dir.display()));
    pack::build(&dir, log)?;
    log(format!("DONE! idiottest.cia and idiottest.3ds are in {}", dir.display()));
    Ok(())
}

#[derive(Default)]
struct App { log: String, rx: Option<Receiver<Option<String>>>, accepted: bool }

impl App {
    fn start(&mut self, path: PathBuf, ctx: egui::Context) {
        let (tx, rx) = channel();
        self.rx = Some(rx);
        self.log.clear();
        std::thread::spawn(move || {
            let send = |s: String| { let _ = tx.send(Some(s)); ctx.request_repaint(); };
            if let Err(e) = process(&path, &send) { send(format!("ERROR: {e}")); }
            let _ = tx.send(None);
            ctx.request_repaint();
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let mut done = false;
        if let Some(rx) = &self.rx {
            while let Ok(m) = rx.try_recv() {
                match m { Some(s) => { self.log.push_str(&s); self.log.push('\n'); } None => done = true }
            }
        }
        if done { self.rx = None; }
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading("The Idiot Test - unofficial 3DS porting tool");
            ui.colored_label(egui::Color32::from_rgb(230, 60, 60), NOTICE);
            ui.separator();
            if !self.accepted {
                if ui.button("I have read the notice").clicked() { self.accepted = true; }
                return;
            }
            let dropped = ui.ctx().input(|i| i.raw.dropped_files.iter().find_map(|f| Some(f.path().to_path_buf())));
            if self.rx.is_some() {
                ui.spinner();
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    ui.heading("Drag and drop your The Idiot Test .swf file here");
                    ui.add_space(20.0);
                });
                if let Some(p) = dropped { self.start(p, ui.ctx().clone()); }
            }
            egui::ScrollArea::vertical().stick_to_bottom(true).show(ui, |ui| ui.monospace(&self.log));
        });
    }
}

fn main() {
    // `cargo run -- path/to/game.swf` also works without the window.
    if let Some(p) = std::env::args_os().nth(1) {
        println!("{NOTICE}\n");
        if let Err(e) = process(Path::new(&p), &|s| println!("{s}")) {
            eprintln!("ERROR: {e}");
            std::process::exit(1);
        }
        return;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([640.0, 480.0]).with_drag_and_drop(true),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("Idiot Test 3DS porter", options, Box::new(|_| Ok(Box::<App>::default()))) {
        eprintln!("Could not open the window: {e}\nUse: cargo run -- path/to/game.swf");
    }
}
