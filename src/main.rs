use eframe::egui;
use egui_term::{TerminalBackend, TerminalView, BackendSettings, BackendCommand, PtyEvent};
use std::sync::mpsc::{channel, Receiver, Sender};

fn main() -> eframe::Result<()> {
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_title("Powershell Master"),
        ..Default::default()
    };
    eframe::run_native(
        "powershell_master",
        native_options,
        Box::new(|cc| Ok(Box::new(MaestriApp::new(cc.egui_ctx.clone())))),
    )
}

#[derive(Clone, PartialEq)]
enum EntityType {
    Terminal,
    Note(String),
    Gemini {
        history: Vec<(String, String)>,
        input: String,
    },
}

struct Node {
    id: usize,
    pos: egui::Pos2,
    size: egui::Vec2,
    entity: EntityType,
    backend: Option<TerminalBackend>,
    title: String,
}

struct MaestriApp {
    pan: egui::Vec2,
    zoom: f32,
    nodes: Vec<Node>,
    next_id: usize,
    maestro_input: String,
    selected_node_id: Option<usize>,
    last_terminal_id: Option<usize>,
    egui_ctx: egui::Context,
    pty_event_rx: Receiver<(u64, PtyEvent)>,
    pty_event_tx: Sender<(u64, PtyEvent)>,
}

impl MaestriApp {
    fn new(ctx: egui::Context) -> Self {
        let (tx, rx) = channel();
        Self {
            pan: egui::Vec2::ZERO,
            zoom: 1.0,
            nodes: Vec::new(),
            next_id: 0,
            maestro_input: String::new(),
            selected_node_id: None,
            last_terminal_id: None,
            egui_ctx: ctx,
            pty_event_rx: rx,
            pty_event_tx: tx,
        }
    }

    fn next_spawn_pos(&self) -> egui::Pos2 {
        let offset = (self.next_id as f32 * 40.0) % 400.0;
        egui::pos2(100.0 + offset, 100.0 + offset)
    }

    fn add_terminal(&mut self, pos: egui::Pos2) {
        let id = self.next_id as u64;
        let settings = BackendSettings {
            shell: "/bin/bash".to_string(),
            ..Default::default()
        };

        match TerminalBackend::new(
            id,
            self.egui_ctx.clone(),
            self.pty_event_tx.clone(),
            settings,
        ) {
            Ok(backend) => {
                self.nodes.push(Node {
                    id: self.next_id,
                    pos,
                    size: egui::vec2(600.0, 400.0),
                    entity: EntityType::Terminal,
                    backend: Some(backend),
                    title: format!("Agente Bash #{}", self.next_id),
                });
                self.next_id += 1;
            }
            Err(e) => {
                eprintln!("Erro ao criar backend do terminal: {:?}", e);
            }
        }
    }

    fn add_gemini(&mut self, pos: egui::Pos2) {
        self.nodes.push(Node {
            id: self.next_id,
            pos,
            size: egui::vec2(400.0, 500.0),
            entity: EntityType::Gemini {
                history: vec![("ai".to_string(), "Olá! Eu sou o Gemini Orchestrator. Como posso ajudar no seu sistema?".to_string())],
                input: String::new(),
            },
            backend: None,
            title: format!("Gemini AI #{}", self.next_id),
        });
        self.next_id += 1;
    }

    fn add_note(&mut self, pos: egui::Pos2) {
        self.nodes.push(Node {
            id: self.next_id,
            pos,
            size: egui::vec2(250.0, 200.0),
            entity: EntityType::Note("Anotações do Powershell Master...".to_string()),
            backend: None,
            title: "Nota".to_string(),
        });
        self.next_id += 1;
    }
}

impl eframe::App for MaestriApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Processar eventos de PTY
        while let Ok((id, event)) = self.pty_event_rx.try_recv() {
            if let PtyEvent::Exit = event {
                println!("Terminal {} encerrou.", id);
            }
        }

        egui::SidePanel::left("maestro_panel").resizable(true).show(ctx, |ui| {
            ui.heading("🎛️ Powershell Master Control");
            ui.separator();
            
            ui.label("Comando para o Agente:");
            ui.text_edit_multiline(&mut self.maestro_input);
            
            if ui.button("🚀 Executar").clicked() {
                if let Some(node_id) = self.selected_node_id {
                    if let Some(node) = self.nodes.iter_mut().find(|n| n.id == node_id) {
                        if let Some(backend) = &mut node.backend {
                            let cmd = format!("{}\n", self.maestro_input);
                            backend.process_command(BackendCommand::Write(cmd.into_bytes()));
                            self.maestro_input.clear();
                        }
                    }
                }
            }

            ui.add_space(20.0);
            ui.separator();
            ui.heading("📂 Adicionar");
            ui.vertical(|ui| {
                if ui.button("🖥️ Agente Bash").clicked() {
                    self.add_terminal(self.next_spawn_pos());
                }
                if ui.button("🤖 Gemini AI").clicked() {
                    self.add_gemini(self.next_spawn_pos());
                }
                if ui.button("📝 Nota").clicked() {
                    self.add_note(self.next_spawn_pos());
                }
            });

            ui.add_space(10.0);
            ui.separator();
            ui.heading("🔍 Visualização");
            ui.horizontal(|ui| {
                if ui.button("➕").on_hover_text("Zoom In").clicked() {
                    self.zoom = (self.zoom * 1.1).clamp(0.1, 10.0);
                }
                if ui.button("➖").on_hover_text("Zoom Out").clicked() {
                    self.zoom = (self.zoom / 1.1).clamp(0.1, 10.0);
                }
                if ui.button("🎯").on_hover_text("Resetar Câmera").clicked() {
                    self.zoom = 1.0;
                    self.pan = egui::Vec2::ZERO;
                }
            });
            ui.label(format!("Zoom: {:.0}%", self.zoom * 100.0));
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.max_rect();
            
            // 1. Processar Zoom (independente de onde o mouse está)
            ui.input(|i| {
                let zoom_delta = i.zoom_delta();
                let scroll_delta = i.smooth_scroll_delta.y;
                
                let mut delta = zoom_delta;
                if delta == 1.0 && scroll_delta != 0.0 && i.modifiers.command {
                    // Zoom com Ctrl + Roda do Mouse
                    delta = (scroll_delta / 200.0).exp();
                }

                if delta != 1.0 {
                    let to_screen = egui::emath::TSTransform::from_translation(self.pan)
                        * egui::emath::TSTransform::from_scaling(self.zoom);
                    let from_screen = to_screen.inverse();

                    let pointer_pos = i.pointer.hover_pos().unwrap_or(rect.center());
                    let world_pos = from_screen * pointer_pos;
                    
                    self.zoom = (self.zoom * delta).clamp(0.1, 10.0);
                    
                    let new_to_screen = egui::emath::TSTransform::from_translation(self.pan)
                        * egui::emath::TSTransform::from_scaling(self.zoom);
                    let new_screen_pos = new_to_screen * world_pos;
                    self.pan -= new_screen_pos - pointer_pos;
                }
            });

            // Transformação de Canvas Atualizada
            let to_screen = egui::emath::TSTransform::from_translation(self.pan)
                * egui::emath::TSTransform::from_scaling(self.zoom);
            let from_screen = to_screen.inverse();

            // 2. Pintar Grade no Fundo
            let painter = ui.painter();
            let grid_size = 50.0 * self.zoom;
            let stroke = egui::Stroke::new(1.0, egui::Color32::from_gray(30));
            for i in 0..=(rect.width() / grid_size) as i32 + 1 {
                let x = i as f32 * grid_size + self.pan.x % grid_size;
                painter.line_segment([egui::pos2(x, 0.0), egui::pos2(x, rect.height())], stroke);
            }
            for i in 0..=(rect.height() / grid_size) as i32 + 1 {
                let y = i as f32 * grid_size + self.pan.y % grid_size;
                painter.line_segment([egui::pos2(0.0, y), egui::pos2(rect.width(), y)], stroke);
            }

            let mut node_to_drag = None;
            let mut node_to_resize = None;
            let mut any_node_interacted = false;
            let mut node_id_to_remove = None;
            let mut node_id_to_front = None;
            let mut command_to_send: Option<String> = None;

            // 3. Renderizar Nós (Usando Area para melhor gerenciamento de camadas e eventos)
            for node in &mut self.nodes {
                let screen_pos = to_screen * node.pos;
                let screen_size = node.size * self.zoom;
                let is_selected = Some(node.id) == self.selected_node_id;

                if is_selected && matches!(node.entity, EntityType::Terminal) {
                    self.last_terminal_id = Some(node.id);
                }

                egui::Area::new(egui::Id::new(node.id))
                    .current_pos(screen_pos)
                    .constrain(false)
                    .order(if is_selected { egui::Order::Foreground } else { egui::Order::Middle })
                    .show(ctx, |ui| {
                        let frame = egui::Frame::window(&ctx.style())
                            .fill(if is_selected { egui::Color32::from_rgb(35, 35, 45) } else { egui::Color32::from_rgb(25, 25, 25) })
                            .stroke(egui::Stroke::new(2.0, if is_selected { egui::Color32::LIGHT_BLUE } else { egui::Color32::from_gray(60) }))
                            .corner_radius(8.0);

                        frame.show(ui, |ui| {
                            ui.set_min_size(screen_size);
                            ui.set_max_size(screen_size);

                            let header_resp = ui.horizontal(|ui| {
                                ui.strong(&node.title);
                                if is_selected {
                                    ui.label(" (focado)");
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button("❌").clicked() {
                                        node_id_to_remove = Some(node.id);
                                    }
                                });
                            }).response;

                            // Expand drag area across header
                            let drag_resp = ui.interact(header_resp.rect, egui::Id::new(node.id).with("drag"), egui::Sense::click_and_drag());

                            if drag_resp.clicked() {
                                self.selected_node_id = Some(node.id);
                                node_id_to_front = Some(node.id);
                                any_node_interacted = true;
                            }
                            if drag_resp.dragged() {
                                self.selected_node_id = Some(node.id);
                                node_to_drag = Some((node.id, drag_resp.drag_delta() / self.zoom));
                                node_id_to_front = Some(node.id);
                                any_node_interacted = true;
                            }

                            ui.separator();

                            match &mut node.entity {
                                EntityType::Terminal => {
                                    if let Some(backend) = &mut node.backend {
                                        let term_view = TerminalView::new(ui, backend)
                                            .set_size(ui.available_size())
                                            .set_focus(is_selected);
                                        let term_resp = ui.add(term_view);
                                        
                                        if is_selected {
                                            term_resp.request_focus();
                                        }
                                        
                                        if term_resp.clicked() {
                                            self.selected_node_id = Some(node.id);
                                            node_id_to_front = Some(node.id);
                                            term_resp.request_focus();
                                            any_node_interacted = true;
                                        }
                                    }
                                }
                                EntityType::Gemini { history, input } => {
                                    ui.vertical(|ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt(format!("scroll_{}", node.id))
                                            .max_height(ui.available_height() - 40.0)
                                            .stick_to_bottom(true)
                                            .show(ui, |ui| {
                                                for (role, msg) in history.iter() {
                                                    let color = if role == "ai" { egui::Color32::LIGHT_BLUE } else { egui::Color32::LIGHT_GREEN };
                                                    ui.horizontal(|ui| {
                                                        ui.colored_label(color, format!("{}:", role.to_uppercase()));
                                                        if role == "ai" {
                                                            if ui.button("▶ Executar").on_hover_text("Enviar para último terminal focado").clicked() {
                                                                command_to_send = Some(msg.clone());
                                                            }
                                                        }
                                                    });
                                                    ui.label(msg);
                                                    ui.add_space(5.0);
                                                }
                                            });
                                        
                                        ui.separator();
                                        ui.horizontal(|ui| {
                                            let text_resp = ui.add_sized(
                                                [ui.available_width() - 50.0, 25.0],
                                                egui::TextEdit::singleline(input).hint_text("Pergunte ao Gemini...")
                                            );

                                            if text_resp.clicked() || text_resp.has_focus() {
                                                self.selected_node_id = Some(node.id);
                                                node_id_to_front = Some(node.id);
                                                any_node_interacted = true;
                                            }

                                            if (text_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))) || ui.button("S").clicked() {
                                                if !input.is_empty() {
                                                    history.push(("user".to_string(), input.clone()));
                                                    history.push(("ai".to_string(), "Olá! No momento sou um simulador. Em breve serei conectado à API real do Gemini para controlar seus terminais!".to_string()));
                                                    input.clear();
                                                }
                                            }
                                        });
                                    });
                                }
                                EntityType::Note(text) => {
                                    let note_resp = ui.add(egui::TextEdit::multiline(text).desired_width(f32::INFINITY));
                                    if note_resp.clicked() || note_resp.has_focus() {
                                        self.selected_node_id = Some(node.id);
                                        node_id_to_front = Some(node.id);
                                        any_node_interacted = true;
                                    }
                                }
                            }
                            
                            // Adicionar handle de resize no canto inferior direito
                            let rect = ui.max_rect();
                            let resize_rect = egui::Rect::from_min_max(
                                rect.max - egui::vec2(15.0, 15.0),
                                rect.max,
                            );
                            let resize_resp = ui.interact(resize_rect, egui::Id::new(node.id).with("resize"), egui::Sense::drag());
                            if resize_resp.dragged() {
                                node_to_resize = Some((node.id, resize_resp.drag_delta() / self.zoom));
                                node_id_to_front = Some(node.id);
                                any_node_interacted = true;
                            }
                            if resize_resp.hovered() || resize_resp.dragged() {
                                ui.painter().rect_filled(resize_rect, 0.0, egui::Color32::from_white_alpha(50));
                            }
                        });
                    });
            }

            // Executar comandos enviados pelo Gemini
            if let Some(cmd) = command_to_send {
                if let Some(term_id) = self.last_terminal_id {
                    if let Some(node) = self.nodes.iter_mut().find(|n| n.id == term_id) {
                        if let Some(backend) = &mut node.backend {
                            backend.process_command(BackendCommand::Write(format!("{}\n", cmd).into_bytes()));
                            self.selected_node_id = Some(node.id);
                            node_id_to_front = Some(node.id);
                        }
                    }
                }
            }

            // 4. Processar Z-Order, Movimentação e Redimensionamento
            if let Some(id) = node_id_to_front {
                if let Some(index) = self.nodes.iter().position(|n| n.id == id) {
                    let node = self.nodes.remove(index);
                    self.nodes.push(node);
                }
            }

            if let Some(id) = node_id_to_remove {
                self.nodes.retain(|n| n.id != id);
                if self.selected_node_id == Some(id) {
                    self.selected_node_id = None;
                }
                if self.last_terminal_id == Some(id) {
                    self.last_terminal_id = None;
                }
            }

            if let Some((id, delta)) = node_to_drag {
                if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) {
                    node.pos += delta;
                }
            }
            if let Some((id, delta)) = node_to_resize {
                if let Some(node) = self.nodes.iter_mut().find(|n| n.id == id) {
                    node.size += delta;
                    // Limitar tamanho minimo
                    node.size.x = node.size.x.max(250.0);
                    node.size.y = node.size.y.max(150.0);
                }
            }

            // 5. Pan do Fundo (permitir mover a tela a qualquer momento usando Botão do Meio ou Ctrl/Cmd + Clique)
            let mut pan_delta = egui::Vec2::ZERO;
            ui.input(|i| {
                if i.pointer.button_down(egui::PointerButton::Middle) {
                    pan_delta = i.pointer.delta();
                } else if i.modifiers.command && i.pointer.button_down(egui::PointerButton::Primary) && !any_node_interacted {
                    pan_delta = i.pointer.delta();
                }
            });
            self.pan += pan_delta;
        });

        ctx.request_repaint();
    }
}
