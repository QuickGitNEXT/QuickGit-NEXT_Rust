//! Real backdrop blur for floating Material surfaces (glow renderer).
//! The paint callback runs after everything beneath the surface is already in
//! the framebuffer, so we copy that region and redraw it blurred and tinted.
use eframe::egui_glow;
use eframe::glow::{self, HasContext as _};
use std::{cell::RefCell, sync::Arc};

#[derive(Clone, Copy)]
struct Gpu {
    owner: usize, // GL context identity; Android can recreate it on resume
    program: glow::Program,
    quad: glow::Buffer,
    tex: glow::Texture,
    vao: Option<glow::VertexArray>, // None only before GL/GLES 3
}
thread_local!(static GPU: RefCell<Option<Gpu>> = const { RefCell::new(None) });

const VERT: &str = "
#if __VERSION__ >= 130
#define attribute in
#define varying out
#endif
attribute vec2 pos;
varying vec2 uv;
void main() { uv = pos * 0.5 + 0.5; gl_Position = vec4(pos, 0.0, 1.0); }";

const FRAG: &str = "
#ifdef GL_ES
precision mediump float;
#endif
#if __VERSION__ >= 130
#define varying in
#define texture2D texture
out vec4 color;
#define gl_FragColor color
#endif
varying vec2 uv;
uniform sampler2D tex;
uniform vec2 size;
uniform float radius, blur;
uniform vec4 tint;
void main() {
    // 48 taps on a golden-angle spiral: smooth blur in a single pass.
    vec3 sum = vec3(0.0);
    for (int i = 0; i < 48; i++) {
        float r = sqrt((float(i) + 0.5) / 48.0) * blur;
        float a = float(i) * 2.39996;
        sum += texture2D(tex, uv + vec2(cos(a), sin(a)) * r / size).rgb;
    }
    // Rounded-rectangle coverage, anti-aliased over one pixel.
    vec2 q = abs(uv * size - size * 0.5) - size * 0.5 + radius;
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
    float m = clamp(0.5 - d, 0.0, 1.0);
    gl_FragColor = vec4(mix(sum / 48.0, tint.rgb, tint.a) * m, m);
}";

unsafe fn create(gl: &glow::Context, owner: usize) -> Option<Gpu> {
    let header = egui_glow::ShaderVersion::get(gl).version_declaration();
    let program = gl.create_program().ok()?;
    for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
        let shader = gl.create_shader(kind).ok()?;
        gl.shader_source(shader, &format!("{header}\n{src}"));
        gl.compile_shader(shader);
        gl.attach_shader(program, shader);
        gl.delete_shader(shader);
    }
    gl.bind_attrib_location(program, 0, "pos");
    gl.link_program(program);
    if !gl.get_program_link_status(program) {
        return None; // the tinted fallback stays visible
    }
    let quad = gl.create_buffer().ok()?;
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(quad));
    let verts: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
    let bytes: Vec<u8> = verts.iter().flat_map(|v| v.to_ne_bytes()).collect();
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, &bytes, glow::STATIC_DRAW);
    let tex = gl.create_texture().ok()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(tex));
    for (name, value) in [
        (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
        (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
        (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
        (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
    }
    let vao = if gl.version().major >= 3 {
        gl.create_vertex_array().ok()
    } else {
        None // egui has no native VAO there and rebinds attributes itself
    };
    Some(Gpu {
        owner,
        program,
        quad,
        tex,
        vao,
    })
}

/// Paint a blurred, tinted rounded rectangle over whatever is already drawn.
pub fn backdrop(painter: &egui::Painter, rect: egui::Rect, radius: f32, tint: egui::Color32) {
    let tint = tint.to_srgba_unmultiplied().map(|c| f32::from(c) / 255.0);
    let callback = egui_glow::CallbackFn::new(move |info, p| {
        let gl = p.gl();
        let owner = Arc::as_ptr(gl) as usize;
        let vp = info.viewport_in_pixels();
        let ppp = info.pixels_per_point;
        GPU.with(|slot| unsafe {
            let mut slot = slot.borrow_mut();
            if slot.map_or(true, |g| g.owner != owner) {
                *slot = create(gl, owner);
            }
            let Some(g) = *slot else { return };
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(g.tex));
            gl.copy_tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGB,
                vp.left_px,
                vp.from_bottom_px,
                vp.width_px,
                vp.height_px,
                0,
            );
            gl.use_program(Some(g.program));
            let u = |n| gl.get_uniform_location(g.program, n);
            gl.uniform_1_i32(u("tex").as_ref(), 0);
            gl.uniform_2_f32(u("size").as_ref(), vp.width_px as f32, vp.height_px as f32);
            gl.uniform_1_f32(u("radius").as_ref(), radius * ppp);
            gl.uniform_1_f32(u("blur").as_ref(), 22.0 * ppp);
            gl.uniform_4_f32(u("tint").as_ref(), tint[0], tint[1], tint[2], tint[3]);
            // egui's own vertex array is still bound inside callbacks. Editing
            // attribute 0 there breaks every later mesh (blank screen), so
            // draw from a private one; egui rebinds its own afterwards.
            if let Some(vao) = g.vao {
                gl.bind_vertex_array(Some(vao));
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(g.quad));
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 8, 0);
            gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            gl.disable_vertex_attrib_array(0);
            if g.vao.is_some() {
                gl.bind_vertex_array(None);
            }
        });
    });
    painter.add(egui::PaintCallback {
        rect,
        callback: Arc::new(callback),
    });
}
