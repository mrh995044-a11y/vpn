#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod tunnel;
use eframe::egui::{self, Align, Align2, Color32, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use std::{sync::mpsc::{self, Receiver, Sender}, time::{Duration, Instant}};
use tunnel::{Mode, Profile, Quota, Session};

const BG: Color32 = Color32::from_rgb(7, 10, 18);
const PANEL: Color32 = Color32::from_rgb(12, 21, 34);
const BORDER: Color32 = Color32::from_rgb(29, 55, 72);
const ACCENT: Color32 = Color32::from_rgb(67, 231, 246);
const TEXT: Color32 = Color32::from_rgb(228, 239, 242);
const MUTED: Color32 = Color32::from_rgb(137, 163, 172);
const AMBER: Color32 = Color32::from_rgb(246, 191, 112);
const RED: Color32 = Color32::from_rgb(255, 148, 161);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page { Dashboard, Profile, Guide }
enum Worker { Probe(u64, Result<u64, String>), Quota(u64, Result<Quota, String>) }

struct CyberTunnel {
    page: Page,
    page_changed: Instant,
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
        Self { page: Page::Dashboard, page_changed: Instant::now(), draft: Profile { uri: String::new(), endpoint: String::new(), token: String::new(), certificate: String::new(), mode: Mode::Tun }, profile: None,
            session: None, starting: None, motion: true, error: None, quota: None, quota_error: None, quota_pending: false, last_quota: None,
            probe_pending: false, probe_error: None, samples: Vec::new(), generation: 0, sender, receiver }
    }
}

fn panel(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let response = Frame::new().fill(PANEL).stroke(Stroke::new(1.0, BORDER)).corner_radius(16).inner_margin(Margin::same(18)).show(ui, add);
    let rect = response.response.rect;
    let painter = ui.painter();
    let y = rect.top() + 1.0;
    painter.line_segment([egui::pos2(rect.left()+25.0,y),egui::pos2(rect.right()-25.0,y)],Stroke::new(1.0,Color32::from_rgba_unmultiplied(75,209,224,30)));
}
fn label(ui:&mut egui::Ui, text:&str, color:Color32, size:f32) { ui.label(RichText::new(text).size(size).color(color)); }
fn accent_button(text:&str) -> egui::Button<'_> {
    egui::Button::new(RichText::new(text).size(12.0).strong().color(Color32::from_rgb(5, 28, 41)))
        .fill(ACCENT).corner_radius(9).min_size(Vec2::new(130.0, 38.0))
}
fn secondary_button(text:&str, active:bool) -> egui::Button<'_> {
    let color = if active { ACCENT } else { TEXT };
    egui::Button::new(RichText::new(text).size(12.0).color(color)).fill(if active {Color32::from_rgb(14, 47, 62)} else {Color32::from_rgb(16, 28, 42)})
        .stroke(Stroke::new(1.0, if active {Color32::from_rgb(50, 148, 169)} else {BORDER})).corner_radius(9).min_size(Vec2::new(120.0, 36.0))
}
fn kicker(ui: &mut egui::Ui, text: &str) { ui.label(RichText::new(text).size(10.0).strong().color(ACCENT)); }

fn nav_item(ui:&mut egui::Ui, text:&str, selected:bool, profile:bool, motion:bool) -> bool {
    let (rect,response)=ui.allocate_exact_size(Vec2::new(ui.available_width(),43.0),Sense::click());
    let t=if motion {ui.ctx().animate_bool_with_time(ui.id().with(("nav",text)),selected || response.hovered(),0.22)} else if selected || response.hovered(){1.0}else{0.0};
    let painter=ui.painter_at(rect);
    let bg=Color32::from_rgba_unmultiplied(24,93,111,(55.0*t) as u8);
    painter.rect_filled(rect,9,bg);
    if selected {painter.rect_filled(Rect::from_min_size(rect.left_top(),Vec2::new(3.0,rect.height())),2,ACCENT);}
    let c=egui::pos2(rect.left()+18.0,rect.center().y);
    let color=if selected {ACCENT}else{MUTED};
    if profile {
        for (y,x) in [(-5.0,-2.0),(5.0,3.0)] {painter.line_segment([c+Vec2::new(-7.0,y),c+Vec2::new(7.0,y)],Stroke::new(1.3,color));painter.circle_filled(c+Vec2::new(x,y),2.5,color);}
    } else {
        for (x,y) in [(-6.0,-6.0),(2.0,-6.0),(-6.0,2.0),(2.0,2.0)] {painter.rect_stroke(Rect::from_min_size(c+Vec2::new(x,y),Vec2::splat(5.0)),1,Stroke::new(1.0,color),StrokeKind::Inside);}
    }
    painter.text(egui::pos2(rect.left()+36.0,rect.center().y),Align2::LEFT_CENTER,text,FontId::proportional(13.0),if selected{TEXT}else{MUTED});
    if selected {painter.text(egui::pos2(rect.right()-12.0,rect.center().y),Align2::CENTER_CENTER,"›",FontId::proportional(18.0),ACCENT);}
    response.clicked()
}

fn arc_points(center:egui::Pos2,radius:f32,start:f32,sweep:f32,steps:usize)->Vec<egui::Pos2> {
    (0..=steps).map(|i|center+Vec2::angled(start+sweep*(i as f32/steps as f32))*radius).collect()
}

fn reactor(ui: &mut egui::Ui, t: f64, running: bool, starting: bool, motion: bool) -> bool {
    let (rect,_) = ui.allocate_exact_size(Vec2::splat(260.0), Sense::hover());
    let center=rect.center();
    let response=ui.interact(Rect::from_center_size(center,Vec2::splat(128.0)),ui.id().with("power-control"),Sense::click());
    let painter=ui.painter_at(rect);
    let phase=if motion {t as f32} else {0.0};
    let active=if motion {ui.ctx().animate_bool_with_time(ui.id().with("reactor-active"),running || starting,0.7)} else if running || starting {1.0}else{0.0};
    let hover=if motion {ui.ctx().animate_bool_with_time(ui.id().with("reactor-hover"),response.hovered(),0.18)} else if response.hovered(){1.0}else{0.0};
    for layer in (0..8).rev() {
        let radius=55.0+layer as f32*9.0;
        let alpha=((10.0-layer as f32)*1.5+active*2.0) as u8;
        painter.circle_filled(center,radius,Color32::from_rgba_unmultiplied(0,205,237,alpha));
    }
    for (r,alpha) in [(119.0,28),(110.0,55),(93.0,65),(78.0,80)] {painter.circle_stroke(center,r,Stroke::new(1.0,Color32::from_rgba_unmultiplied(80,183,210,alpha)));}
    // Rotating arcs and dots are decorative; they never assert that the tunnel is authenticated.
    let spin=phase*(0.12+active*0.55);
    painter.add(egui::Shape::line(arc_points(center,110.0,spin,1.05,32),Stroke::new(2.0,ACCENT)));
    painter.add(egui::Shape::line(arc_points(center,110.0,spin+std::f32::consts::PI,0.65,24),Stroke::new(1.4,Color32::from_rgb(77,116,242))));
    painter.add(egui::Shape::line(arc_points(center,93.0,-spin*1.25,0.75,24),Stroke::new(1.5,Color32::from_rgb(111,169,255))));
    // Decorative scan segments and satellites, independent of connection status.
    for index in 0..12 {
        let angle = index as f32 * std::f32::consts::TAU / 12.0 + phase * 0.18;
        let brightness = if motion { (0.5 + 0.5 * (phase * 2.0 - index as f32 * 0.8).sin()) * 100.0 } else { 50.0 };
        painter.add(egui::Shape::line(arc_points(center, 119.0, angle, 0.12, 5), Stroke::new(2.0, Color32::from_rgba_unmultiplied(103, 230, 245, brightness as u8))));
    }
    if motion {
        for index in 0..3 {
            let progress = ((phase * 0.22 + index as f32 / 3.0) % 1.0).abs();
            let angle = -phase * 0.38 + index as f32 * 2.09;
            let dot = center + Vec2::angled(angle) * (69.0 + progress * 18.0);
            painter.circle_filled(dot, 4.5, Color32::from_rgba_unmultiplied(80, 224, 247, ((1.0-progress)*35.0) as u8));
            painter.circle_filled(dot, 1.5, Color32::from_rgba_unmultiplied(138, 238, 255, ((1.0-progress)*180.0) as u8));
        }
    }
    for index in 0..72 {
        let a=index as f32*std::f32::consts::TAU/72.0+spin*0.12;
        let dir=Vec2::angled(a);let inner=if index%6==0{98.0}else{101.0};
        painter.line_segment([center+dir*inner,center+dir*104.0],Stroke::new(1.0,Color32::from_rgba_unmultiplied(106,183,207,120)));
    }
    for (index,radius) in [110.0,93.0,119.0].iter().enumerate(){
        let a=spin*(if index==1{-1.25}else{1.0})+index as f32*2.1;
        let dot=center+Vec2::angled(a)* *radius;
        painter.circle_filled(dot,6.0,Color32::from_rgba_unmultiplied(43,227,243,20));painter.circle_filled(dot,2.5,ACCENT);
    }
    if motion && (running || starting) {
        for delay in [0.0,1.4] {let progress=((phase+delay)/2.8).fract();let alpha=((1.0-progress)*65.0) as u8;painter.circle_stroke(center,62.0+progress*34.0,Stroke::new(1.4,Color32::from_rgba_unmultiplied(58,223,238,alpha)));}
    }
    painter.circle_filled(center,65.0,Color32::from_rgb(16,42,55));
    painter.circle_stroke(center,65.0,Stroke::new(1.5,Color32::from_rgb(43+(hover*38.0) as u8,126+(hover*70.0) as u8,153+(hover*60.0) as u8)));
    painter.circle_filled(center,57.0,Color32::from_rgb(11,28,41));
    painter.add(egui::Shape::line(arc_points(center+Vec2::new(0.0,-8.0),19.0,-0.75*std::f32::consts::PI,1.5*std::f32::consts::PI,36),Stroke::new(2.8,ACCENT)));
    painter.line_segment([center+Vec2::new(0.0,-36.0),center+Vec2::new(0.0,-11.0)],Stroke::new(3.0,ACCENT));
    painter.text(center+Vec2::new(0.0,34.0),Align2::CENTER_CENTER,if starting{"STARTING"}else if running{"DISCONNECT"}else{"CONNECT"},FontId::proportional(10.0),ACCENT);
    response.on_hover_text(if starting{"Starting Xray"}else if running{"Stop the Xray process"}else{"Start the Xray process"}).clicked()
}

impl CyberTunnel {
    fn go(&mut self, page:Page) { if self.page!=page { self.page=page; self.page_changed=Instant::now(); } }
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
        let Some(profile) = self.profile.as_ref() else {self.error=Some("Add and save a VLESS profile first.".into());self.go(Page::Profile);return;};
        match Session::start(profile) { Ok(session)=>{self.session=Some(session);self.starting=Some(Instant::now());self.error=None;self.samples.clear();self.generation=self.generation.wrapping_add(1);}, Err(e)=>self.error=Some(e) }
    }
    fn launch_probe(&mut self) {
        if self.probe_pending {return;}
        let Some(profile)=self.profile.clone() else {self.go(Page::Profile);self.error=Some("Add and save a VLESS profile first.".into());return;};
        self.probe_pending=true;self.probe_error=None;let tx=self.sender.clone();let id=self.generation;
        std::thread::spawn(move || {let _=tx.send(Worker::Probe(id,tunnel::probe(&profile.uri)));});
    }
    fn save_profile(&mut self) {
        if self.session.is_some() {self.error=Some("Disconnect before changing the profile.".into());return;}
        if let Err(e)=tunnel::xray_config(&self.draft) {self.error=Some(e);return;}
        let n=[&self.draft.endpoint,&self.draft.token,&self.draft.certificate].iter().filter(|v| !v.trim().is_empty()).count();
        if n!=0 && n!=3 {self.error=Some("For telemetry, provide the API URL, token, and certificate, or leave all three empty.".into());return;}
        self.profile=Some(self.draft.clone());self.generation=self.generation.wrapping_add(1);self.quota=None;self.quota_error=None;self.last_quota=None;self.samples.clear();self.probe_error=None;self.error=None;self.go(Page::Dashboard);
    }
    fn sidebar(&mut self, ctx:&egui::Context) {
        egui::SidePanel::left("nav").resizable(false).exact_width(210.0).frame(Frame::new().fill(Color32::from_rgb(8,13,23)).inner_margin(Margin::same(18)).stroke(Stroke::new(1.0,BORDER))).show(ctx, |ui| {
            ui.add_space(5.0);
            let (logo,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),50.0),Sense::hover());
            let p=ui.painter_at(logo);let c=logo.left_center()+Vec2::new(19.0,0.0);
            p.rect_filled(Rect::from_center_size(c,Vec2::splat(37.0)),11,Color32::from_rgb(11,44,61));
            p.rect_stroke(Rect::from_center_size(c,Vec2::splat(37.0)),11,Stroke::new(1.0,Color32::from_rgb(39,125,146)),StrokeKind::Inside);
            p.add(egui::Shape::closed_line(vec![c+Vec2::new(0.0,-11.0),c+Vec2::new(9.0,-7.0),c+Vec2::new(8.0,3.0),c+Vec2::new(0.0,10.0),c+Vec2::new(-8.0,3.0),c+Vec2::new(-9.0,-7.0)],Stroke::new(1.5,ACCENT)));
            p.text(c+Vec2::new(27.0,-5.0),Align2::LEFT_CENTER,"CYBERTUNNEL",FontId::proportional(15.0),TEXT);
            p.text(c+Vec2::new(27.0,11.0),Align2::LEFT_CENTER,"NATIVE  /  RUST",FontId::proportional(9.0),MUTED);
            ui.add_space(42.0);label(ui,"W O R K S P A C E",MUTED,9.0);ui.add_space(10.0);
            if nav_item(ui,"Overview",self.page==Page::Dashboard,false,self.motion){self.go(Page::Dashboard);}
            ui.add_space(4.0);
            if nav_item(ui,"Connection profile",self.page==Page::Profile,true,self.motion){self.go(Page::Profile);}
            ui.add_space(4.0);
            if nav_item(ui,"How to connect",self.page==Page::Guide,true,self.motion){self.go(Page::Guide);}
            ui.add_space(22.0);ui.separator();ui.add_space(12.0);
            ui.checkbox(&mut self.motion,RichText::new("Smooth animations").size(11.0).color(TEXT));
            label(ui,"Switch off to reduce redraws.",MUTED,10.0);
            ui.with_layout(Layout::bottom_up(Align::Min),|ui|{
                label(ui,"NATIVE EDITION    /    0.3",MUTED,9.0);ui.add_space(8.0);
                label(ui,"DESIGNED FOR YOUR SPACE",ACCENT,9.0);ui.add_space(5.0);
            });
        });
    }
    fn dashboard(&mut self, ui:&mut egui::Ui, ctx:&egui::Context) {
        ui.horizontal(|ui|{kicker(ui,"●  YOUR NETWORK");label(ui," /  OVERVIEW",MUTED,10.0);});
        ui.add_space(6.0);
        ui.horizontal(|ui| {ui.label(RichText::new("Connection overview").size(30.0).strong().color(TEXT));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.add(secondary_button("Edit profile  →",false)).clicked(){self.go(Page::Profile);}});});
        label(ui,"Your connection, clearly in view.",MUTED,13.0);ui.add_space(17.0);
        if let Some(error)=self.error.as_ref(){ui.label(RichText::new(error).color(RED).size(12.0));ui.add_space(10.0);}
        let running=self.session.is_some();let starting=self.starting.is_some();
        ui.columns(2, |cols| {
            panel(&mut cols[0], |ui| {
                ui.set_min_width(ui.available_width());ui.set_min_height(397.0);
                ui.horizontal(|ui|{kicker(ui,"CONNECTION STATUS");ui.with_layout(Layout::right_to_left(Align::Center),|ui|{label(ui,if starting {"●  STARTING"} else if running {"●  PROCESS RUNNING"} else {"●  DISCONNECTED"},if starting {AMBER} else if running {ACCENT} else {RED},10.0);});});
                ui.add_space(4.0);ui.label(RichText::new("Your tunnel").size(18.0).strong().color(TEXT));
                ui.vertical_centered(|ui| {let time=ctx.input(|i|i.time);if reactor(ui,time,running,starting,self.motion){self.connect_or_disconnect();}
                    ui.label(RichText::new(if starting {"Starting Xray..."} else if running {"Xray process is running"} else {"Ready when you are"}).size(16.0).strong().color(TEXT));
                    label(ui,if running {"Process running does not verify the VPN connection."} else {"Click the power core to connect."},MUTED,10.5);
                });
                ui.add_space(12.0);ui.separator();ui.add_space(8.0);
                ui.horizontal(|ui|{label(ui,"MODE",MUTED,9.0);label(ui,match self.profile.as_ref().map(|p|p.mode) {Some(Mode::Tun)=>"DEVICE TUNNEL",Some(Mode::Proxy)=>"HTTP PROXY",None=>"NOT SET"},TEXT,10.0);ui.with_layout(Layout::right_to_left(Align::Center),|ui|{label(ui,"VLESS  /  REALITY",MUTED,10.0);});});
            });
            panel(&mut cols[1], |ui| {
                ui.set_min_width(ui.available_width());ui.set_min_height(397.0);
                kicker(ui,"YOUR ALLOWANCE");ui.add_space(4.0);ui.label(RichText::new("Monthly usage").size(18.0).strong().color(TEXT));
                label(ui,"VPS telemetry  /  optional",MUTED,10.5);ui.add_space(15.0);
                let percent=self.quota.as_ref().map(|q|(q.used_gb/q.limit_gb).clamp(0.0,1.0)).unwrap_or(0.0);
                let drawn=if self.motion {ctx.animate_value_with_time(ui.id().with("quota-progress"),percent as f32,0.8)}else{percent as f32};
                let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),168.0),Sense::hover());let p=ui.painter_at(r);let c=egui::pos2(r.center().x,r.bottom()-19.0);let radius=108.0_f32.min(r.width()/2.0-14.0);
                p.add(egui::Shape::line(arc_points(c,radius,std::f32::consts::PI,std::f32::consts::PI,72),Stroke::new(9.0,Color32::from_rgb(30,48,62))));
                for i in 0..31 {let a=std::f32::consts::PI+(i as f32/30.0)*std::f32::consts::PI;let d=Vec2::angled(a);p.line_segment([c+d*(radius+13.0),c+d*(radius+16.0)],Stroke::new(1.0,Color32::from_rgb(58,91,104)));}
                if self.quota.is_some() && drawn>0.001 {p.add(egui::Shape::line(arc_points(c,radius,std::f32::consts::PI,std::f32::consts::PI*drawn,72),Stroke::new(9.0,if percent>=0.85{AMBER}else{ACCENT})));}
                p.text(c+Vec2::new(0.0,-45.0),Align2::CENTER_CENTER,self.quota.as_ref().map(|_|format!("{:.1}%",percent*100.0)).unwrap_or_else(||"—".into()),FontId::proportional(34.0),TEXT);
                p.text(c+Vec2::new(0.0,-18.0),Align2::CENTER_CENTER,"OF MONTHLY LIMIT",FontId::proportional(10.0),MUTED);
                ui.add_space(10.0);ui.columns(2,|c|{label(&mut c[0],"●  USED",MUTED,10.0);label(&mut c[0],&self.quota.as_ref().map(|q|format!("{:.3} GB",q.used_gb)).unwrap_or_else(||"— GB".into()),TEXT,21.0);label(&mut c[1],"●  REMAINING",MUTED,10.0);label(&mut c[1],&self.quota.as_ref().map(|q|format!("{:.3} GB",q.remaining_gb)).unwrap_or_else(||"— GB".into()),TEXT,21.0);});
                ui.add_space(17.0);ui.separator();ui.add_space(10.0);
                if let Some(q)=&self.quota {label(ui,&format!("●  {}    /    RESET DAY {}",q.status,q.reset_day),if q.status=="LOCKED" {RED}else{ACCENT},10.0)} else {label(ui,self.quota_error.as_deref().unwrap_or("○  No telemetry connected"),MUTED,10.5)};
            });
        });
        ui.add_space(13.0);
        panel(ui,|ui|{
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui|{kicker(ui,"SERVER REACHABILITY");ui.with_layout(Layout::right_to_left(Align::Center),|ui|{label(ui,"TCP  /  ON DEMAND",MUTED,9.0);});});
            ui.add_space(5.0);ui.horizontal(|ui|{ui.label(RichText::new("Test your connection").size(18.0).strong().color(TEXT));ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.add_enabled(!self.probe_pending,accent_button(if self.probe_pending {"TESTING..."} else {"TEST SERVER  ↗"})).clicked(){self.launch_probe();}});});
            ui.add_space(8.0);ui.horizontal(|ui|{label(ui,&self.samples.last().map(|v|format!("{} ms",v)).unwrap_or_else(||"Not tested".into()),ACCENT,23.0);if !self.samples.is_empty(){label(ui,&format!("   LAST {} REAL TCP TESTS",self.samples.len()),MUTED,10.0);}});
            if let Some(e)=&self.probe_error {label(ui,e,RED,11.0);}
            if self.samples.len()>=2 {
                let (r,_)=ui.allocate_exact_size(Vec2::new(ui.available_width(),45.0),Sense::hover());let p=ui.painter_at(r);
                for n in 0..3 {let y=r.top()+n as f32*19.0;p.line_segment([egui::pos2(r.left(),y),egui::pos2(r.right(),y)],Stroke::new(1.0,Color32::from_rgb(24,44,56)));}
                let min=*self.samples.iter().min().unwrap() as f32;let max=*self.samples.iter().max().unwrap() as f32;
                let points=self.samples.iter().enumerate().map(|(i,v)|egui::pos2(r.left()+i as f32*r.width()/(self.samples.len()-1) as f32,r.bottom()-4.0-(*v as f32-min)/(max-min).max(1.0)*(r.height()-8.0))).collect();
                p.add(egui::Shape::line(points,Stroke::new(2.0,ACCENT)));
            }
            ui.add_space(4.0);label(ui,"TCP handshake only — not a speed test or proof of an authenticated VPN.",MUTED,10.5);
        });
        ui.add_space(12.0);
        panel(ui,|ui|{ui.set_min_width(ui.available_width());label(ui,"IMPORTANT  /  TUN is experimental and has no persistent kill switch. Traffic may bypass the tunnel if Xray exits. Verify IP, IPv6 and DNS before relying on it.",AMBER,11.0);});
    }
    fn profile_page(&mut self, ui:&mut egui::Ui) {
        ui.horizontal(|ui|{kicker(ui,"●  YOUR NETWORK");label(ui," /  PROFILE",MUTED,10.0);});ui.add_space(6.0);
        ui.label(RichText::new("Connection profile").size(30.0).strong().color(TEXT));label(ui,"A few details and you are ready to connect.",MUTED,13.0);ui.add_space(17.0);
        if let Some(e)=&self.error{label(ui,e,RED,12.0);ui.add_space(10.0);}
        panel(ui,|ui|{
            ui.set_min_width(ui.available_width());kicker(ui,"01   CHOOSE A MODE");ui.add_space(7.0);
            ui.add_enabled_ui(self.session.is_none(), |ui| {ui.horizontal(|ui|{if ui.add(secondary_button("◉   DEVICE TUNNEL",self.draft.mode==Mode::Tun).min_size(Vec2::new(190.0,42.0))).clicked(){self.draft.mode=Mode::Tun;}if ui.add(secondary_button("◉   HTTP PROXY",self.draft.mode==Mode::Proxy).min_size(Vec2::new(190.0,42.0))).clicked(){self.draft.mode=Mode::Proxy;}});});
            ui.add_space(6.0);label(ui,if self.draft.mode==Mode::Tun {"Experimental: changes Windows routes and DNS. No persistent kill switch."} else {"Only applications configured for 127.0.0.1:17890 use this proxy."},AMBER,11.0);
            ui.add_space(18.0);ui.separator();ui.add_space(16.0);kicker(ui,"02   IMPORT CONNECTION");ui.add_space(5.0);
            label(ui,"VLESS CONNECTION URI",MUTED,10.0);ui.add_space(4.0);
            ui.add(egui::TextEdit::multiline(&mut self.draft.uri).font(FontId::monospace(12.0)).desired_rows(3).desired_width(f32::INFINITY).hint_text("Paste your vless:// connection link here"));
            ui.add_space(18.0);ui.separator();ui.add_space(16.0);kicker(ui,"03   QUOTA TELEMETRY  /  OPTIONAL");
            label(ui,"Only needed if your server provides the CyberTunnel API.",MUTED,11.0);ui.add_space(9.0);
            ui.columns(2,|cols|{
                label(&mut cols[0],"API URL",MUTED,10.0);cols[0].add_space(4.0);cols[0].add(egui::TextEdit::singleline(&mut self.draft.endpoint).desired_width(f32::INFINITY).hint_text("https://server:8443/quota"));
                label(&mut cols[1],"API TOKEN",MUTED,10.0);cols[1].add_space(4.0);cols[1].add(egui::TextEdit::singleline(&mut self.draft.token).password(true).desired_width(f32::INFINITY).hint_text("Your private API token"));
            });
            ui.add_space(10.0);label(ui,"SERVER CERTIFICATE (PEM)",MUTED,10.0);ui.add_space(4.0);
            ui.add(egui::TextEdit::multiline(&mut self.draft.certificate).font(FontId::monospace(11.0)).desired_rows(4).desired_width(f32::INFINITY).hint_text("-----BEGIN CERTIFICATE-----"));
            ui.add_space(13.0);label(ui,"The profile stays in this session. Xray uses a temporary local config while running.",MUTED,11.0);
            ui.add_space(13.0);ui.horizontal(|ui|{if ui.add_enabled(self.session.is_none(),accent_button("SAVE PROFILE  →")).clicked(){self.save_profile();}if ui.add(secondary_button("BACK",false)).clicked(){self.go(Page::Dashboard);}if self.session.is_some(){label(ui,"Disconnect to change settings.",AMBER,10.0);}});
        });
    }
    fn guide_page(&mut self,ui:&mut egui::Ui) {
        ui.horizontal(|ui|{kicker(ui,"●  YOUR NETWORK");label(ui," /  GUIDE",MUTED,10.0);});ui.add_space(6.0);
        ui.label(RichText::new("Let's get connected").size(30.0).strong().color(TEXT));label(ui,"A quick guide to your first connection.",MUTED,13.0);ui.add_space(17.0);
        panel(ui,|ui|{
            ui.set_min_width(ui.available_width());
            for (number,title,detail) in [
                ("01","Prepare your VPS","Upload setup-vps.sh to a fresh Debian 12 or Ubuntu 22.04 VPS with root/sudo. Follow VPS-QUICKSTART.txt in your download."),
                ("02","Copy the connection profile","When setup finishes, copy the VLESS link privately. For quota information also copy the API URL, token, and complete certificate."),
                ("03","Set up the app","Open Connection profile. Choose a mode, paste the VLESS link, and optionally enter all three telemetry fields. Click Save profile."),
                ("04","Connect and check","Return to Overview and click the power core. Process running only means Xray started. Verify your public IP, IPv6, and DNS before relying on it."),
                ("05","Test reachability","Press Test server to measure one TCP handshake on the current network route. This is not a speed test or a VPN authentication check.")
            ] {
                ui.horizontal_top(|ui|{
                    let (r,_)=ui.allocate_exact_size(Vec2::splat(34.0),Sense::hover());let p=ui.painter_at(r);p.rect_filled(r,9,Color32::from_rgb(15,48,62));p.rect_stroke(r,9,Stroke::new(1.0,BORDER),StrokeKind::Inside);p.text(r.center(),Align2::CENTER_CENTER,number,FontId::proportional(11.0),ACCENT);
                    ui.vertical(|ui|{ui.label(RichText::new(title).size(14.0).strong().color(TEXT));label(ui,detail,MUTED,11.5);});
                });
                ui.add_space(13.0);
            }
            ui.separator();ui.add_space(10.0);label(ui,"IMPORTANT: TUN is experimental and has no persistent kill switch. HTTP proxy mode only covers configured applications. Mobile and VPS data limits still apply.",AMBER,11.0);
            ui.add_space(14.0);if ui.add(accent_button("OPEN PROFILE  →")).clicked(){self.go(Page::Profile);}
        });
    }

}

impl eframe::App for CyberTunnel {
    fn update(&mut self, ctx:&egui::Context, _frame:&mut eframe::Frame) {
        self.poll();
        self.sidebar(ctx);
        egui::CentralPanel::default().frame(Frame::new().fill(BG).inner_margin(Margin::same(25))).show(ctx,|ui|{
            let bounds=ui.max_rect();let p=ui.painter();
            // Subtle ambient geometry is decoration only; it is never displayed as network data.
            let time=if self.motion {ctx.input(|i|i.time) as f32}else{0.0};
            let center=bounds.right_top()+Vec2::new(-60.0,55.0);
            for i in 0..6 {p.circle_stroke(center,55.0+i as f32*34.0,Stroke::new(1.0,Color32::from_rgba_unmultiplied(42,116,147,10+i*3)));}
            for i in 0..14 {let a=i as f32*1.83+time*0.05;let pos=center+Vec2::angled(a)*(100.0+i as f32*10.0);p.circle_filled(pos,1.2,Color32::from_rgba_unmultiplied(95,210,232,45));}
            // Ambient scanning arcs and drifting lights are purely decorative.
            for i in 0..4 {
                let radius = 95.0 + i as f32 * 42.0;
                let angle = time * (0.08 + i as f32 * 0.025) + i as f32 * 1.8;
                p.add(egui::Shape::line(arc_points(center, radius, angle, 0.48, 24), Stroke::new(1.3, Color32::from_rgba_unmultiplied(70, 203, 232, 40))));
            }
            for i in 0..24 {
                let x = (i * 149 % 997) as f32 / 997.0;
                let y = (i * 211 % 991) as f32 / 991.0;
                let drift = if self.motion { (time * 0.32 + i as f32).sin() * 8.0 } else { 0.0 };
                let alpha = if self.motion { 18.0 + 24.0 * (0.5 + 0.5 * (time * 1.1 + i as f32).sin()) } else { 25.0 };
                p.circle_filled(egui::pos2(bounds.left() + x * bounds.width(), bounds.top() + y * bounds.height() + drift), 1.2, Color32::from_rgba_unmultiplied(110, 216, 240, alpha as u8));
            }
            egui::ScrollArea::vertical().auto_shrink([false,false]).show(ui,|ui|{
                ui.set_max_width(1100.0);
                let elapsed=self.page_changed.elapsed().as_secs_f32();
                if self.motion && elapsed<0.3 {ui.add_space((1.0-(elapsed/0.3).min(1.0))*12.0);}
                match self.page {Page::Dashboard=>self.dashboard(ui,ctx),Page::Profile=>self.profile_page(ui),Page::Guide=>self.guide_page(ui)}
                ui.add_space(18.0);ui.horizontal(|ui|{label(ui,"CYBERTUNNEL  /  NATIVE RUST",MUTED,9.0);ui.with_layout(Layout::right_to_left(Align::Center),|ui|{label(ui,"YOUR NETWORK. YOUR RULES.",MUTED,9.0);});});
            });
        });
        // Smooth animation can be disabled to reduce GPU/CPU redraws.
        ctx.request_repaint_after(if self.motion {Duration::from_millis(16)} else {Duration::from_millis(500)});
    }
}

fn main() -> eframe::Result {
    let options=eframe::NativeOptions { viewport:egui::ViewportBuilder::default().with_inner_size([1120.0,800.0]).with_min_inner_size([850.0,650.0]), ..Default::default() };
    eframe::run_native("CyberTunnel Native",options,Box::new(|cc|{
        let mut visuals=egui::Visuals::dark();visuals.override_text_color=Some(TEXT);visuals.widgets.noninteractive.bg_fill=PANEL;visuals.widgets.inactive.bg_fill=Color32::from_rgb(17,31,41);visuals.widgets.hovered.bg_fill=Color32::from_rgb(28,58,61);visuals.selection.bg_fill=Color32::from_rgb(43,105,100);cc.egui_ctx.set_visuals(visuals);
        let mut style=(*cc.egui_ctx.style()).clone();style.spacing.item_spacing=Vec2::new(10.0,8.0);style.spacing.button_padding=Vec2::new(12.0,8.0);style.animation_time=0.22;cc.egui_ctx.set_style(style);
        Ok(Box::<CyberTunnel>::default())
    }))
}
