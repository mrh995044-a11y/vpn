#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod tunnel;
use eframe::egui::{self, Align, Align2, Color32, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Vec2};
use std::{sync::mpsc::{self, Receiver, Sender}, time::{Duration, Instant}};
use tunnel::{Mode, Profile, Quota, Session};

const BG: Color32 = Color32::from_rgb(7, 10, 18);
const PANEL: Color32 = Color32::from_rgb(14, 23, 34);
const BORDER: Color32 = Color32::from_rgb(37, 58, 68);
const ACCENT: Color32 = Color32::from_rgb(150, 246, 232);
const TEXT: Color32 = Color32::from_rgb(228, 239, 242);
const MUTED: Color32 = Color32::from_rgb(137, 163, 172);
const AMBER: Color32 = Color32::from_rgb(246, 191, 112);
const RED: Color32 = Color32::from_rgb(255, 148, 161);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Dashboard, Profile }
enum Worker { Probe(u64, Result<u64, String>), Quota(u64, Result<Quota, String>) }

struct CyberTunnel {
    page: Page,
    draft: Profile,
    profile: Option<Profile>,
    session: Option<Session>,
    starting: Option<Instant>,
    motion: bool,
    error: Option<String>,
    quota: Option<Quota>,
    quota_error: Option<String>,
    quota_pending: bool,
    last_quota: Option<Instant>,
    probe_pending: bool,
    probe_error: Option<String>,
    samples: Vec<u64>,
    generation: u64,
    sender: Sender<Worker>,
    receiver: Receiver<Worker>,
}

impl Default for CyberTunnel {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self { page: Page::Dashboard, draft: Profile { uri: String::new(), endpoint: String::new(), token: String::new(), certificate: String::new(), mode: Mode::Tun }, profile: None,
            session: None, starting: None, motion: true, error: None, quota: None, quota_error: None, quota_pending: false, last_quota: None,
            probe_pending: false, probe_error: None, samples: Vec::new(), generation: 0, sender, receiver }
    }
}

fn panel(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).corner_radius(13).inner_margin(Margin::same(17)).show(ui, add);
}
fn label(ui:&mut egui::Ui, text:&str, color:Color32, size:f32) { ui.label(RichText::new(text).size(size).color(color)); }
fn accent_button(text:&str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).size(12.0).strong().color(Color32::from_rgb(10, 41, 38)))
        .fill(ACCENT).corner_radius(8).min_size(Vec2::new(118.0, 34.0))
}
fn secondary_button(text:&str, active:bool) -> egui::Button<'_> {
    let color = if active { ACCENT } else { TEXT };
    egui::Button::new(RichText::new(text).size(12.0).color(color)).fill(if active {Color32::from_rgb(25, 52, 55)} else {Color32::from_rgb(19, 31, 41)})
        .stroke(Stroke::new(1.0, if active {Color32::from_rgb(75, 133, 129)} else {BORDER})).corner_radius(8).min_size(Vec2::new(110.0, 31.0))
}
fn kicker(ui: &mut egui::Ui, text: &str) { ui.label(RichText::new(text).size(10.0).strong().color(ACCENT)); }

fn reactor(ui: &mut egui::Ui, t: f64, running: bool, starting: bool, motion: bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(230.0), Sense::click());
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let phase = if motion {t as f32} else {0.0};
    let glow = if running { 0.5 + 0.5 * (phase * 1.7).sin() } else { 0.15 };
    painter.circle_filled(center, 101.0 + glow * 5.0, Color32::from_rgba_unmultiplied(41, 166, 155, 12));
    for (r, color) in [(101.0,Color32::from_rgb(49,79,84)),(88.0,Color32::from_rgb(45,88,91)),(72.0,Color32::from_rgb(71,133,130))] { painter.circle_stroke(center,r,Stroke::new(1.0,color)); }
    let spin = if running || starting {phase * 0.65} else {0.0};
    for index in 0..48 {
        let a = index as f32 * std::f32::consts::TAU / 48.0 + spin * 0.15;
        let dir = Vec2::angled(a);
        painter.line_segment([center + dir*92.0, center + dir*if index%4==0 {97.0} else {95.0}],Stroke::new(1.0,Color32::from_rgb(79,130,128)));
    }
    for index in 0..3 {
        let a = spin + index as f32 * std::f32::consts::TAU / 3.0;
        let dot = center + Vec2::angled(a) * 101.0;
        painter.circle_filled(dot,if index==0 {3.5} else {2.0},ACCENT);
    }
    painter.circle_filled(center, 57.0, if response.hovered() {Color32::from_rgb(35,82,82)} else {Color32::from_rgb(25,58,62)});
    painter.circle_stroke(center, 57.0, Stroke::new(1.5,if response.hovered() {ACCENT} else {Color32::from_rgb(93,167,158)}));
    painter.line_segment([center+Vec2::new(0.0,-29.0),center+Vec2::new(0.0,-5.0)],Stroke::new(3.0,ACCENT));
    let points:Vec<_>=(0..=28).map(|i| {let a=-0.75+(i as f32/28.0)*(std::f32::consts::TAU+1.5); center+Vec2::new(a.sin(),a.cos())*20.0+Vec2::new(0.0,-10.0)}).collect();
    painter.add(egui::Shape::line(points,Stroke::new(2.4,ACCENT)));
    painter.text(center+Vec2::new(0.0,31.0),Align2::CENTER_CENTER,if starting {"STARTING"} else if running {"DISCONNECT"} else {"CONNECT"},FontId::proportional(9.0),ACCENT);
    response.on_hover_text(if starting {"Starting Xray"} else if running {"Stop the Xray process"} else {"Start the Xray process"}).clicked()
}

impl CyberTunnel {
    fn poll(&mut self) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                Worker::Probe(id, result) => { self.probe_pending=false; if id==self.generation {match result {Ok(ms)=>{self.samples.push(ms);if self.samples.len()>8{self.samples.remove(0);} self.probe_error=None},Err(e)=>self.probe_error=Some(e)}} }
                Worker::Quota(id, result) => { self.quota_pending=false; if id==self.generation {match result {Ok(q)=>{self.quota=Some(q);self.quota_error=None},Err(e)=>{self.quota=None;self.quota_error=Some(e)}}} }
            }
        }
        if let Some(session) = self.session.as_mut() {
            match session.is_alive() {
                Ok(false) => { self.session.take(); self.starting=None; self.samples.clear(); self.generation=self.generation.wrapping_add(1); self.error=Some("Xray exited. Check the profile, local port, and Windows network settings.".into()); }
                Err(e) => {self.session.take();self.starting=None;self.error=Some(e);}
                Ok(true) => {if self.starting.is_some_and(|t| t.elapsed()>=Duration::from_millis(1200)){self.starting=None;}}
            }
        }
        let due=self.last_quota.map(|t|t.elapsed()>=Duration::from_secs(30)).unwrap_or(true);
        if !self.quota_pending && due {
            if let Some(p) = self.profile.clone().filter(|p| !p.endpoint.trim().is_empty() && !p.token.trim().is_empty() && !p.certificate.trim().is_empty()) {
                self.quota_pending=true; self.last_quota=Some(Instant::now()); let tx=self.sender.clone();let id=self.generation;
                std::thread::spawn(move || {let _=tx.send(Worker::Quota(id,tunnel::fetch_quota(&p)));});
            }
        }
    }
    fn connect_or_disconnect(&mut self) {
        if self.starting.is_some() { return; }
        if self.session.is_some() {self.session.take();self.error=None;self.samples.clear();self.generation=self.generation.wrapping_add(1);return;}
        let Some(profile) = self.profile.as_ref() else {self.error=Some("Add and save a VLESS profile first.".into());self.page=Page::Profile;return;};
        match Session::start(profile) { Ok(session)=>{self.session=Some(session);self.starting=Some(Instant::now());self.error=None;self.samples.clear();self.generation=self.generation.wrapping_add(1);}, Err(e)=>self.error=Some(e) }
    }
    fn launch_probe(&mut self) {
        if self.probe_pending {return;}
        let Some(profile)=self.profile.clone() else {self.page=Page::Profile;self.error=Some("Add and save a VLESS profile first.".into());return;};
        self.probe_pending=true;self.probe_error=None;let tx=self.sender.clone();let id=self.generation;
        std::thread::spawn(move || {let _=tx.send(Worker::Probe(id,tunnel::probe(&profile.uri)));});
    }
    fn save_profile(&mut self) {
        if self.session.is_some() {self.error=Some("Disconnect before changing the profile.".into());return;}
        if let Err(e)=tunnel::xray_config(&self.draft) {self.error=Some(e);return;}
        let n=[&self.draft.endpoint,&self.draft.token,&self.draft.certificate].iter().filter(|v| !v.trim().is_empty()).count();
        if n!=0 && n!=3 {self.error=Some("For telemetry, provide the API URL, token, and certificate, or leave all three empty.".into());return;}
        self.profile=Some(self.draft.clone());self.generation=self.generation.wrapping_add(1);self.quota=None;self.quota_error=None;self.last_quota=None;self.samples.clear();self.probe_error=None;self.error=None;self.page=Page::Dashboard;
    }
    fn sidebar(&mut self, ctx:&egui::Context) {
        egui::SidePanel::left("nav").resizable(false).exact_width(190.0).frame(Frame::new().fill(Color32::from_rgb(9,14,22)).inner_margin(Margin::same(18)).stroke(Stroke::new(1.0,BORDER))).show(ctx, |ui| {
            ui.add_space(8.0);
            ui.label(RichText::new("◈  CYBERTUNNEL").size(17.0).strong().color(ACCENT));
            label(ui,"NATIVE RUST EDITION",MUTED,9.0);
            ui.add_space(38.0);kicker(ui,"WORKSPACE");ui.add_space(7.0);
            if ui.add(secondary_button("Overview",self.page==Page::Dashboard).min_size(Vec2::new(150.0,34.0))).clicked(){self.page=Page::Dashboard;}
            if ui.add(secondary_button("Connection profile",self.page==Page::Profile).min_size(Vec2::new(150.0,34.0))).clicked(){self.page=Page::Profile;}
            ui.add_space(18.0);ui.separator();ui.add_space(8.0);
            ui.checkbox(&mut self.motion,RichText::new("Animate interface").size(11.0).color(TEXT));
            label(ui,"Turn off to reduce redraws.",MUTED,10.0);
            ui.with_layout(Layout::bottom_up(Align::Min),|ui|{label(ui,"EXPERIMENTAL  •  V 0.2",MUTED,9.0);ui.add_space(8.0);label(ui,"Your network, your rules.",TEXT,11.0);});
        });
    }
    fn dashboard(&mut self, ui:&mut egui::Ui, ctx:&egui::Context) {
        kicker(ui,"YOUR PRIVATE NETWORK   /   001");
        ui.horizontal(|ui| {ui.label(RichText::new("Your connection.").size(29.0).strong().color(TEXT));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.add(secondary_button("Edit profile",false)).clicked(){self.page=Page::Profile;}});});
        label(ui,"A calmer corner of the internet, just for you.",MUTED,12.0);ui.add_space(14.0);
        if let Some(error)=self.error.as_ref(){ui.label(RichText::new(error).color(RED).size(12.0));ui.add_space(9.0);}
        let running=self.session.is_some();let starting=self.starting.is_some();
        ui.columns(2, |cols| {
            panel(&mut cols[0], |ui| {
                ui.set_min_height(352.0);kicker(ui,"CONNECTION STATUS");
                ui.horizontal(|ui|{ui.label(RichText::new("Your tunnel").size(18.0).strong().color(TEXT));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{label(ui,if starting {"STARTING"} else if running {"PROCESS RUNNING"} else {"DISCONNECTED"},if starting {AMBER} else if running {ACCENT} else {RED},10.0);});});
                ui.vertical_centered(|ui| {let time=ctx.input(|i|i.time);if reactor(ui,time,running,starting,self.motion){self.connect_or_disconnect();}ui.add_space(4.0);ui.label(RichText::new(if starting {"Starting Xray..."} else if running {"Xray process is running"} else {"Ready when you are"}).size(16.0).strong().color(TEXT));label(ui,if running {"Process status is not proof the tunnel is working."} else {"Save your profile, then connect."},MUTED,10.0);});
            });
            panel(&mut cols[1], |ui| {
                ui.set_min_height(352.0);kicker(ui,"YOUR ALLOWANCE");ui.label(RichText::new("Monthly usage").size(18.0).strong().color(TEXT));ui.add_space(16.0);
                let percent=self.quota.as_ref().map(|q|(q.used_gb/q.limit_gb).clamp(0.0,1.0)).unwrap_or(0.0);
                let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),125.0),Sense::hover()); let p=ui.painter_at(r);let c=egui::pos2(r.center().x,r.bottom()-7.0);let radius=85.0_f32.min(r.width()/2.0-12.0);
                let arc=|part:f32| -> Vec<egui::Pos2> {(0..=60).map(|i|{let a=std::f32::consts::PI+(i as f32/60.0)*std::f32::consts::PI*part;c+Vec2::angled(a)*radius}).collect()};
                p.add(egui::Shape::line(arc(1.0),Stroke::new(8.0,Color32::from_rgb(35,54,65))));
                if self.quota.is_some(){p.add(egui::Shape::line(arc(percent as f32),Stroke::new(8.0,if percent>=0.85{AMBER}else{ACCENT})));}
                p.text(c+Vec2::new(0.0,-32.0),Align2::CENTER_CENTER,self.quota.as_ref().map(|_|format!("{:.1}%",percent*100.0)).unwrap_or_else(||"—".into()),FontId::proportional(28.0),TEXT);
                p.text(c+Vec2::new(0.0,-8.0),Align2::CENTER_CENTER,"OF MONTHLY LIMIT",FontId::proportional(9.0),MUTED);
                ui.add_space(15.0);ui.columns(2,|c|{label(&mut c[0],"USED",MUTED,9.0);label(&mut c[0],&self.quota.as_ref().map(|q|format!("{:.3} GB",q.used_gb)).unwrap_or_else(||"— GB".into()),TEXT,18.0);label(&mut c[1],"REMAINING",MUTED,9.0);label(&mut c[1],&self.quota.as_ref().map(|q|format!("{:.3} GB",q.remaining_gb)).unwrap_or_else(||"— GB".into()),TEXT,18.0);});
                ui.add_space(16.0);ui.separator();ui.add_space(8.0);
                if let Some(q)=&self.quota {label(ui,&format!("{}  •  resets day {}",q.status,q.reset_day),if q.status=="LOCKED" {RED}else{ACCENT},10.0)} else {label(ui,self.quota_error.as_deref().unwrap_or("No telemetry connected"),MUTED,10.0)};
            });
        });
        ui.add_space(12.0);
        panel(ui,|ui|{
            kicker(ui,"SERVER REACHABILITY");ui.horizontal(|ui|{ui.label(RichText::new("Test your connection.").size(18.0).strong().color(TEXT));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.add_enabled(!self.probe_pending,accent_button(if self.probe_pending {"TESTING..."} else {"TEST SERVER"})).clicked(){self.launch_probe();}});});
            ui.add_space(8.0);ui.horizontal(|ui|{label(ui,&self.samples.last().map(|v|format!("{} ms",v)).unwrap_or_else(||"Not tested".into()),ACCENT,24.0);if !self.samples.is_empty(){label(ui,&format!("Last {} real TCP tests",self.samples.len()),MUTED,10.0);}});
            if let Some(e)=&self.probe_error {label(ui,e,RED,10.0);}
            if self.samples.len()>=2 {let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),42.0),Sense::hover());let p=ui.painter_at(r);let min=*self.samples.iter().min().unwrap() as f32;let max=*self.samples.iter().max().unwrap() as f32;let points=self.samples.iter().enumerate().map(|(i,v)|egui::pos2(r.left()+i as f32*r.width()/(self.samples.len()-1) as f32,r.bottom()-4.0-(*v as f32-min)/(max-min).max(1.0)*(r.height()-8.0))).collect();p.add(egui::Shape::line(points,Stroke::new(2.0,ACCENT)));}
            label(ui,"A TCP handshake is not a speed test or proof of an authenticated VPN.",MUTED,10.0);
        });
        ui.add_space(12.0);
        panel(ui,|ui|{label(ui,"IMPORTANT: TUN is experimental and has no persistent kill switch. Traffic may bypass the tunnel when Xray exits. Verify IP, IPv6 and DNS before relying on it.",AMBER,11.0);});
    }
    fn profile_page(&mut self, ui:&mut egui::Ui) {
        kicker(ui,"CONNECTION SETTINGS   /   002");ui.label(RichText::new("Your profile.").size(29.0).strong().color(TEXT));label(ui,"Add your VLESS URI and optional quota API credentials.",MUTED,12.0);ui.add_space(15.0);
        if let Some(e)=&self.error{label(ui,e,RED,12.0);ui.add_space(8.0);}
        panel(ui,|ui|{
            kicker(ui,"01  CONNECTION MODE");ui.add_space(8.0);
            ui.add_enabled_ui(self.session.is_none(), |ui| {ui.horizontal(|ui|{if ui.add(secondary_button("Device tunnel",self.draft.mode==Mode::Tun)).clicked(){self.draft.mode=Mode::Tun;}if ui.add(secondary_button("HTTP proxy",self.draft.mode==Mode::Proxy)).clicked(){self.draft.mode=Mode::Proxy;}});});
            label(ui,if self.draft.mode==Mode::Tun {"TUN changes routes and DNS; it can disrupt connectivity. No persistent kill switch."} else {"Only applications configured for 127.0.0.1:17890 use this proxy."},AMBER,10.0);
            ui.add_space(14.0);ui.separator();ui.add_space(13.0);kicker(ui,"02  VLESS CONNECTION URI");ui.add_space(6.0);
            ui.add(egui::TextEdit::multiline(&mut self.draft.uri).desired_rows(3).desired_width(f32::INFINITY).hint_text("vless://..."));
            ui.add_space(14.0);ui.separator();ui.add_space(13.0);kicker(ui,"03  TELEMETRY  •  OPTIONAL");label(ui,"Only required if your server provides the CyberTunnel quota API.",MUTED,10.0);ui.add_space(6.0);
            label(ui,"API URL",MUTED,10.0);ui.add(egui::TextEdit::singleline(&mut self.draft.endpoint).desired_width(f32::INFINITY).hint_text("https://your-server:8443/quota"));
            ui.add_space(5.0);label(ui,"API TOKEN",MUTED,10.0);ui.add(egui::TextEdit::singleline(&mut self.draft.token).password(true).desired_width(f32::INFINITY));
            ui.add_space(5.0);label(ui,"API CERTIFICATE (PEM)",MUTED,10.0);ui.add(egui::TextEdit::multiline(&mut self.draft.certificate).desired_rows(4).desired_width(f32::INFINITY).hint_text("-----BEGIN CERTIFICATE-----"));
            ui.add_space(12.0);label(ui,"Credentials remain in this session. A temporary Xray config is written to your user data directory.",MUTED,10.0);
            ui.add_space(10.0);ui.horizontal(|ui|{if ui.add_enabled(self.session.is_none(),accent_button("Save profile")).clicked(){self.save_profile();}if ui.add(secondary_button("Back",false)).clicked(){self.page=Page::Dashboard;}});
        });
    }
}

impl eframe::App for CyberTunnel {
    fn update(&mut self, ctx:&egui::Context, _frame:&mut eframe::Frame) {
        self.poll();
        self.sidebar(ctx);
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(24))).show(ctx,|ui|{
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{ui.set_max_width(1100.0);if self.page==Page::Dashboard {self.dashboard(ui,ctx);} else {self.profile_page(ui);}});
        });
        // Keep animation inexpensive and allow the user to disable it; do not claim a RAM target.
        ctx.request_repaint_after(if !self.motion {Duration::from_millis(500)} else if self.session.is_some() {Duration::from_millis(50)} else {Duration::from_millis(100)});
    }
}

fn main() -> eframe::Result {
    let options=eframe::NativeOptions { viewport:egui::ViewportBuilder::default().with_inner_size([1120.0,800.0]).with_min_inner_size([850.0,650.0]), ..Default::default() };
    eframe::run_native("CyberTunnel Native",options,Box::new(|cc|{
        let mut visuals=egui::Visuals::dark();visuals.override_text_color=Some(TEXT);visuals.widgets.noninteractive.bg_fill=PANEL;visuals.widgets.inactive.bg_fill=Color32::from_rgb(17,31,41);visuals.widgets.hovered.bg_fill=Color32::from_rgb(28,58,61);visuals.selection.bg_fill=Color32::from_rgb(43,105,100);cc.egui_ctx.set_visuals(visuals);
        Ok(Box::<CyberTunnel>::default())
    }))
}
