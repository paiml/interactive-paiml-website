//! WebGL2 and DOM driver for the group-by-bars scene (wasm32 only).
//!
//! Time comes from `performance.now()`. The `requestAnimationFrame` timestamp is not used:
//! it is not a reliable clock under every capture harness.

use crate::payload::Payload;
use crate::scene::{self, Frame, LabelKind, HEIGHT, WIDTH};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{
    Document, Element, HtmlCanvasElement, HtmlElement, Node, Performance,
    WebGl2RenderingContext as Gl, WebGlBuffer, WebGlProgram, WebGlShader,
};

const VERT: &str = "#version 300 es\n\
    in vec2 a_pos;\n\
    in vec4 a_color;\n\
    out vec4 v_color;\n\
    void main() { gl_Position = vec4(a_pos, 0.0, 1.0); v_color = a_color; }\n";

const FRAG: &str = "#version 300 es\n\
    precision mediump float;\n\
    in vec4 v_color;\n\
    out vec4 o_color;\n\
    void main() { o_color = v_color; }\n";

const FLOATS_PER_VERTEX: i32 = 6;
const VERTICES_PER_RECT: usize = 6;

struct Scene {
    payload: Payload,
    gl: Gl,
    buffer: WebGlBuffer,
    pos_loc: u32,
    color_loc: u32,
    performance: Performance,
    start_ms: f64,
    labels: Vec<HtmlElement>,
}

impl Scene {
    fn now(&self) -> f64 {
        self.performance.now()
    }

    fn draw(&self) {
        let t = self.now() - self.start_ms;
        let frame = scene::frame(&self.payload, t);
        self.upload_and_draw(&frame);
        self.update_labels(&frame);
    }

    fn upload_and_draw(&self, frame: &Frame) {
        let verts = vertices(frame);
        let count = (verts.len() as i32) / FLOATS_PER_VERTEX;
        let array = js_sys::Float32Array::new_with_length(verts.len() as u32);
        array.copy_from(&verts);
        let gl = &self.gl;
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.buffer));
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &array, Gl::DYNAMIC_DRAW);
        let [r, g, b, a] = scene::BACKGROUND_RGBA;
        gl.clear_color(r, g, b, a);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        gl.enable_vertex_attrib_array(self.pos_loc);
        gl.vertex_attrib_pointer_with_i32(
            self.pos_loc,
            2,
            Gl::FLOAT,
            false,
            FLOATS_PER_VERTEX * 4,
            0,
        );
        gl.enable_vertex_attrib_array(self.color_loc);
        gl.vertex_attrib_pointer_with_i32(
            self.color_loc,
            4,
            Gl::FLOAT,
            false,
            FLOATS_PER_VERTEX * 4,
            8,
        );
        gl.draw_arrays(Gl::TRIANGLES, 0, count);
    }

    fn update_labels(&self, frame: &Frame) {
        for (el, label) in self.labels.iter().zip(frame.labels.iter()) {
            el.set_text_content(Some(&label.text));
            let style = el.style();
            let _ = style.set_property("left", &format!("{}%", label.x / WIDTH * 100.0));
            let _ = style.set_property("top", &format!("{}%", label.y / HEIGHT * 100.0));
            let colour = match (label.kind, label.highlight) {
                (_, true) => "#ffb000",
                (LabelKind::Name, false) => "#c4bfb3",
                (LabelKind::Value, false) => "#ebe7dd",
            };
            let _ = style.set_property("color", colour);
        }
    }
}

/// Two triangles per rectangle, as clip-space `x, y, r, g, b, a` vertices.
fn vertices(frame: &Frame) -> Vec<f32> {
    let mut out = Vec::with_capacity(frame.rects.len() * VERTICES_PER_RECT * 6);
    for r in &frame.rects {
        let (x0, y0) = (r.x, r.y);
        let (x1, y1) = (r.x + r.w, r.y + r.h);
        let corners = [(x0, y0), (x1, y0), (x0, y1), (x0, y1), (x1, y0), (x1, y1)];
        for (px, py) in corners {
            out.push((2.0 * px / WIDTH - 1.0) as f32);
            out.push((1.0 - 2.0 * py / HEIGHT) as f32);
            out.extend_from_slice(&r.rgba);
        }
    }
    out
}

fn compile(gl: &Gl, kind: u32, src: &str) -> Result<WebGlShader, JsValue> {
    let shader = gl
        .create_shader(kind)
        .ok_or_else(|| JsValue::from_str("create_shader failed"))?;
    gl.shader_source(&shader, src);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        Err(JsValue::from_str(
            &gl.get_shader_info_log(&shader).unwrap_or_default(),
        ))
    }
}

fn program(gl: &Gl) -> Result<WebGlProgram, JsValue> {
    let prog = gl
        .create_program()
        .ok_or_else(|| JsValue::from_str("create_program failed"))?;
    gl.attach_shader(&prog, &compile(gl, Gl::VERTEX_SHADER, VERT)?);
    gl.attach_shader(&prog, &compile(gl, Gl::FRAGMENT_SHADER, FRAG)?);
    gl.link_program(&prog);
    if gl
        .get_program_parameter(&prog, Gl::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        gl.use_program(Some(&prog));
        Ok(prog)
    } else {
        Err(JsValue::from_str(
            &gl.get_program_info_log(&prog).unwrap_or_default(),
        ))
    }
}

fn label_element(
    doc: &Document,
    root: &Element,
    label: &scene::Label,
) -> Result<HtmlElement, JsValue> {
    let el: HtmlElement = doc.create_element("div")?.dyn_into()?;
    let style = el.style();
    let _ = style.set_property("position", "absolute");
    let _ = style.set_property(
        "transform",
        match label.kind {
            LabelKind::Name => "translate(-50%, 0)",
            LabelKind::Value => "translate(-50%, -100%)",
        },
    );
    let _ = style.set_property("white-space", "nowrap");
    let _ = style.set_property("font-family", "system-ui, sans-serif");
    let _ = style.set_property(
        "font-size",
        match label.kind {
            LabelKind::Name => "22px",
            LabelKind::Value => "28px",
        },
    );
    root.append_child(&el)?;
    Ok(el)
}

/// Embed mode (`?embed=1`): move the root to the body and hide everything else, so the
/// capture is the scene alone.
fn isolate(doc: &Document, root: &Element) -> Result<(), JsValue> {
    let body = doc
        .body()
        .ok_or_else(|| JsValue::from_str("document has no body"))?;
    let root_node: &Node = root.as_ref();
    body.append_child(root_node)?;
    let body_el: &Element = body.as_ref();
    let kids = body_el.children();
    for i in 0..kids.length() {
        if let Some(kid) = kids.item(i) {
            if !kid.is_same_node(Some(root_node)) {
                if let Ok(html) = kid.dyn_into::<HtmlElement>() {
                    let _ = html.style().set_property("display", "none");
                }
            }
        }
    }
    let style = body.style();
    let _ = style.set_property("margin", "0");
    let _ = style.set_property("background", scene::BACKGROUND_HEX);
    let _ = style.set_property("overflow", "hidden");
    if let Some(html) = doc.document_element() {
        if let Ok(html) = html.dyn_into::<HtmlElement>() {
            let _ = html
                .style()
                .set_property("background", scene::BACKGROUND_HEX);
        }
    }
    let root_style = root
        .dyn_ref::<HtmlElement>()
        .ok_or_else(|| JsValue::from_str("root is not an HTML element"))?
        .style();
    let _ = root_style.set_property("position", "fixed");
    let _ = root_style.set_property("inset", "0");
    let _ = root_style.set_property("width", "100vw");
    let _ = root_style.set_property("height", "100vh");
    let _ = root_style.set_property("background", scene::BACKGROUND_HEX);
    Ok(())
}

fn mount_one(
    window: &web_sys::Window,
    doc: &Document,
    root: &Element,
    embed: bool,
) -> Result<(), JsValue> {
    let canvas: HtmlCanvasElement = root
        .query_selector("[data-sim-canvas]")?
        .ok_or_else(|| JsValue::from_str("missing [data-sim-canvas]"))?
        .dyn_into()?;
    let json = canvas
        .get_attribute("data-sim-data")
        .ok_or_else(|| JsValue::from_str("missing data-sim-data"))?;
    let payload = Payload::parse(&json).map_err(|e| JsValue::from_str(&e))?;

    canvas.set_width(WIDTH as u32);
    canvas.set_height(HEIGHT as u32);
    if embed {
        let style = canvas
            .dyn_ref::<HtmlElement>()
            .ok_or_else(|| JsValue::from_str("canvas is not an HTML element"))?
            .style();
        let _ = style.set_property("width", "100vw");
        let _ = style.set_property("height", "100vh");
        let _ = style.set_property("display", "block");
    }
    let gl: Gl = canvas
        .get_context("webgl2")?
        .ok_or_else(|| JsValue::from_str("webgl2 unavailable"))?
        .dyn_into()?;
    let prog = program(&gl)?;
    let pos_loc = gl.get_attrib_location(&prog, "a_pos") as u32;
    let color_loc = gl.get_attrib_location(&prog, "a_color") as u32;
    let buffer = gl
        .create_buffer()
        .ok_or_else(|| JsValue::from_str("create_buffer failed"))?;
    gl.viewport(0, 0, WIDTH as i32, HEIGHT as i32);
    gl.enable(Gl::BLEND);
    gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);

    let initial = scene::frame(&payload, 0.0);
    let labels = initial
        .labels
        .iter()
        .map(|l| label_element(doc, root, l))
        .collect::<Result<Vec<_>, _>>()?;
    if !payload.title.is_empty() {
        let title: HtmlElement = doc.create_element("div")?.dyn_into()?;
        title.set_text_content(Some(&payload.title));
        let style = title.style();
        let _ = style.set_property("position", "absolute");
        let _ = style.set_property("left", "8.3%");
        let _ = style.set_property("top", "6%");
        let _ = style.set_property("color", "#ebe7dd");
        let _ = style.set_property("font-size", "36px");
        let _ = style.set_property("font-family", "system-ui, sans-serif");
        root.append_child(&title)?;
    }

    let performance = window
        .performance()
        .ok_or_else(|| JsValue::from_str("no performance clock"))?;
    let scene = Rc::new(RefCell::new(Scene {
        payload,
        gl,
        buffer,
        pos_loc,
        color_loc,
        start_ms: performance.now(),
        performance,
        labels,
    }));

    if let Some(reset) = root.query_selector("[data-sim-action=\"reset\"]")? {
        let target = scene.clone();
        let on_click = Closure::<dyn FnMut()>::new(move || {
            let mut s = target.borrow_mut();
            s.start_ms = s.now();
        });
        reset.add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref())?;
        on_click.forget();
    }

    // Paint the first frame now, so the canvas holds the scene before any capture can run.
    // Waiting for the first requestAnimationFrame left the canvas unpainted (white) at frame 0.
    scene.borrow().draw();
    animate(window.clone(), scene);
    Ok(())
}

/// Drive `draw` once per animation frame for the life of the page.
fn animate(window: web_sys::Window, scene: Rc<RefCell<Scene>>) {
    let slot: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
    let next = slot.clone();
    let again = window.clone();
    let tick = Closure::<dyn FnMut()>::new(move || {
        scene.borrow().draw();
        if let Some(cb) = next.borrow().as_ref() {
            let _ = again.request_animation_frame(cb.as_ref().unchecked_ref());
        }
    });
    let _ = window.request_animation_frame(tick.as_ref().unchecked_ref());
    *slot.borrow_mut() = Some(tick);
}

/// Mount every `[data-sim-root]` on the page. Returns how many scenes were mounted.
#[wasm_bindgen]
pub fn mount() -> Result<u32, JsValue> {
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
    let doc = window
        .document()
        .ok_or_else(|| JsValue::from_str("no document"))?;
    let embed = window.location().search()?.contains("embed=1");
    let roots = doc.query_selector_all("[data-sim-root]")?;
    let mut mounted = 0;
    for i in 0..roots.length() {
        let root: Element = roots
            .item(i)
            .ok_or_else(|| JsValue::from_str("root vanished"))?
            .dyn_into()?;
        if embed && mounted == 0 {
            isolate(&doc, &root)?;
        }
        mount_one(&window, &doc, &root, embed)?;
        mounted += 1;
    }
    Ok(mounted)
}
