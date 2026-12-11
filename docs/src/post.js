// The kernel itself, compiled to WebAssembly and carried in this page, and a small viewer for what it returns.
const kernel = (() => {
  let ex;
  return {
    async load() {
      const text = document.getElementById("kernel").textContent.replace(/\s+/g, "");
      const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
      ex = (await WebAssembly.instantiate(bytes, {})).instance.exports;
    },
    run(script) {
      const src = new TextEncoder().encode(script);
      const at = ex.alloc(src.length);
      new Uint8Array(ex.memory.buffer, at, src.length).set(src);
      const out = ex.run(at, src.length);
      const len = new DataView(ex.memory.buffer).getUint32(out, true);
      const reply = JSON.parse(new TextDecoder().decode(new Uint8Array(ex.memory.buffer, out + 4, len)));
      ex.free(at, src.length);
      ex.free(out, len + 4);
      return reply;
    },
  };
})();

const FACE_VS = `
attribute vec3 p, n, c; attribute float f, a;
uniform vec3 R, U, T, C, S, hi; uniform float H;
varying vec3 vn, vc; varying float va;
void main() {
  vec3 q = p - C;
  gl_Position = vec4(dot(q, R) * S.x, dot(q, U) * S.y, -dot(q, T) * S.z, 1.0);
  vn = vec3(dot(n, R), dot(n, U), dot(n, T));
  vc = abs(f - H) < 0.5 ? hi : c;
  va = a;
}`;
const FACE_FS = `
precision mediump float;
varying vec3 vn, vc; varying float va;
void main() {
  vec3 N = normalize(vn);
  if (!gl_FrontFacing) N = -N;
  float d = max(dot(N, normalize(vec3(-0.45, 0.6, 0.66))), 0.0);
  gl_FragColor = vec4(vc * (0.56 + 0.5 * d), va);
}`;
const LINE_VS = `
attribute vec3 p;
uniform vec3 R, U, T, C, S; uniform vec2 O;
void main() {
  vec3 q = p - C;
  gl_Position = vec4(dot(q, R) * S.x + O.x, dot(q, U) * S.y + O.y, -dot(q, T) * S.z - 0.0004, 1.0);
}`;
const LINE_FS = `precision mediump float; uniform vec4 col; void main() { gl_FragColor = col; }`;

const rgb = (css) => {
  const m = css.trim().match(/^#(..)(..)(..)$/);
  return m ? m.slice(1).map((h) => parseInt(h, 16) / 255) : [0.5, 0.5, 0.5];
};

class Viewer {
  constructor(canvas, onHover) {
    this.canvas = canvas;
    this.onHover = onHover;
    const gl = (this.gl = canvas.getContext("webgl", { antialias: true, premultipliedAlpha: false }));
    if (!gl) return;
    const program = (vs, fs) => {
      const prog = gl.createProgram();
      for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
        const sh = gl.createShader(type);
        gl.shaderSource(sh, src);
        gl.compileShader(sh);
        gl.attachShader(prog, sh);
      }
      gl.linkProgram(prog);
      return prog;
    };
    this.faceProg = program(FACE_VS, FACE_FS);
    this.lineProg = program(LINE_VS, LINE_FS);
    this.buf = {};
    this.az = 0.62;
    this.el = 0.42;
    this.hover = -1;
    this.counts = { solid: 0, clear: 0, edges: 0, wire: 0, special: 0 };
    let drag = null;
    canvas.addEventListener("pointerdown", (e) => {
      drag = [e.clientX, e.clientY];
      this.spin = false;
      canvas.setPointerCapture(e.pointerId);
    });
    canvas.addEventListener("pointerup", () => (drag = null));
    canvas.addEventListener("pointerleave", () => this.setHover(-1));
    canvas.addEventListener("pointermove", (e) => {
      if (drag) {
        this.az -= (e.clientX - drag[0]) * 0.01;
        this.el = Math.max(-1.5, Math.min(1.5, this.el + (e.clientY - drag[1]) * 0.01));
        drag = [e.clientX, e.clientY];
        this.draw();
      } else {
        const box = canvas.getBoundingClientRect();
        this.setHover(this.pick(((e.clientX - box.left) / box.width) * 2 - 1, 1 - ((e.clientY - box.top) / box.height) * 2));
      }
    });
    new ResizeObserver(() => this.draw()).observe(canvas);
  }

  setHover(face) {
    if (face === this.hover) return;
    this.hover = face;
    this.onHover && this.onHover(face);
    this.draw();
  }

  axes() {
    const [ca, sa, ce, se] = [Math.cos(this.az), Math.sin(this.az), Math.cos(this.el), Math.sin(this.el)];
    const T = [ce * ca, ce * sa, se], R = [-sa, ca, 0];
    return { R, T, U: [T[1] * R[2] - T[2] * R[1], T[2] * R[0] - T[0] * R[2], T[0] * R[1] - T[1] * R[0]] };
  }

  // colour(face) gives [r, g, b, alpha] for a face; options choose what else is drawn
  set(solid, colour, options = {}) {
    const gl = this.gl;
    if (!gl) return;
    this.solid = solid;
    this.options = options;
    const { pos, normal, tris, face } = solid;
    const lo = [1e30, 1e30, 1e30], hi = [-1e30, -1e30, -1e30];
    for (let i = 0; i < pos.length; i++) {
      lo[i % 3] = Math.min(lo[i % 3], pos[i]);
      hi[i % 3] = Math.max(hi[i % 3], pos[i]);
    }
    if (!options.keepView || !this.centre) {
      this.centre = lo.map((x, k) => (x + hi[k]) / 2);
      this.radius = Math.hypot(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) / 2 || 1;
    }
    // faces: three corners a triangle, the opaque ones first
    const order = [...Array(tris.length / 3).keys()];
    const shade = solid.faces.map((_, f) => colour(f));
    order.sort((s, t) => (shade[face[t]][3] >= 1) - (shade[face[s]][3] >= 1));
    const data = new Float32Array(order.length * 3 * 11);
    let at = 0, solidCount = 0;
    for (const t of order) {
      const col = shade[face[t]];
      if (col[3] >= 1) solidCount += 3;
      for (let k = 0; k < 3; k++) {
        const v = tris[3 * t + k] * 3;
        data.set([pos[v], pos[v + 1], pos[v + 2], normal[v], normal[v + 1], normal[v + 2], col[0], col[1], col[2], face[t], col[3]], at);
        at += 11;
      }
    }
    const fill = (name, array) => {
      this.buf[name] = this.buf[name] || gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buf[name]);
      gl.bufferData(gl.ARRAY_BUFFER, array, gl.STATIC_DRAW);
      return array.length;
    };
    fill("faces", data);
    this.counts.solid = solidCount;
    this.counts.clear = order.length * 3 - solidCount;
    // edges of the solid, as line segments; those of one kind can be picked out in colour
    const lines = [], special = [];
    for (const edge of solid.edges) {
      const into = options.mark === edge.kind ? special : lines;
      for (let i = 0; i + 5 < edge.p.length; i += 3) into.push(...edge.p.slice(i, i + 6));
    }
    this.counts.edges = fill("edges", new Float32Array(lines)) / 3;
    this.counts.special = fill("special", new Float32Array(special)) / 3;
    // the sides of the triangles, for when the mesh itself is the subject
    const wire = [];
    if (options.wire) {
      for (let t = 0; t < tris.length; t += 3) {
        for (let k = 0; k < 3; k++) {
          const a = tris[t + k] * 3, b = tris[t + ((k + 1) % 3)] * 3;
          wire.push(pos[a], pos[a + 1], pos[a + 2], pos[b], pos[b + 1], pos[b + 2]);
        }
      }
    }
    this.counts.wire = fill("wire", new Float32Array(wire)) / 3;
    this.draw();
  }

  draw() {
    const gl = this.gl, canvas = this.canvas;
    if (!gl || !this.solid) return;
    const scale = Math.min(window.devicePixelRatio || 1, 2);
    const [w, h] = [Math.round(canvas.clientWidth * scale), Math.round(canvas.clientHeight * scale)];
    if (canvas.width !== w || canvas.height !== h) [canvas.width, canvas.height] = [w, h];
    gl.viewport(0, 0, w, h);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.enable(gl.DEPTH_TEST);
    const { R, U, T } = this.axes();
    const fit = 0.92 / this.radius;
    const S = [fit * Math.min(1, h / w), fit * Math.min(1, w / h), 0.5 / this.radius];
    const css = getComputedStyle(canvas);
    const camera = (prog) => {
      gl.useProgram(prog);
      for (const [name, value] of Object.entries({ R, U, T, C: this.centre, S })) gl.uniform3fv(gl.getUniformLocation(prog, name), value);
    };
    const attributes = (prog, buffer, layout, stride) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buf[buffer]);
      let offset = 0;
      for (const [name, size] of layout) {
        const loc = gl.getAttribLocation(prog, name);
        gl.enableVertexAttribArray(loc);
        gl.vertexAttribPointer(loc, size, gl.FLOAT, false, stride * 4, offset * 4);
        offset += size;
      }
    };
    // faces, pushed back a hair so that the edges drawn on them win
    camera(this.faceProg);
    gl.uniform1f(gl.getUniformLocation(this.faceProg, "H"), this.hover);
    gl.uniform3fv(gl.getUniformLocation(this.faceProg, "hi"), rgb(css.getPropertyValue("--hover")));
    attributes(this.faceProg, "faces", [["p", 3], ["n", 3], ["c", 3], ["f", 1], ["a", 1]], 11);
    gl.enable(gl.POLYGON_OFFSET_FILL);
    gl.polygonOffset(1, 1);
    gl.disable(gl.BLEND);
    gl.drawArrays(gl.TRIANGLES, 0, this.counts.solid);
    gl.disable(gl.POLYGON_OFFSET_FILL);
    // lines: drawn a few times a fraction of a pixel apart, which is how WebGL gets a line thicker than one pixel
    camera(this.lineProg);
    const stroke = (buffer, count, colour, width) => {
      if (!count) return;
      attributes(this.lineProg, buffer, [["p", 3]], 3);
      gl.uniform4fv(gl.getUniformLocation(this.lineProg, "col"), colour);
      for (const [dx, dy] of width > 1 ? [[-1, -1], [1, -1], [-1, 1], [1, 1]] : [[0, 0]]) {
        gl.uniform2f(gl.getUniformLocation(this.lineProg, "O"), (dx * width * 0.5) / w, (dy * width * 0.5) / h);
        gl.drawArrays(gl.LINES, 0, count);
      }
    };
    const ink = [...rgb(css.getPropertyValue("--ink")), 1];
    stroke("wire", this.counts.wire, [...rgb(css.getPropertyValue("--ink")), 0.35], 1);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    stroke("wire", this.counts.wire, [...rgb(css.getPropertyValue("--ink")), 0.3], 1);
    gl.disable(gl.BLEND);
    stroke("edges", this.counts.edges, ink, scale > 1 ? 1.6 : 1.2);
    stroke("special", this.counts.special, [...rgb(css.getPropertyValue("--accent")), 1], scale > 1 ? 2.2 : 1.6);
    // faces that are only hinted at: see-through, and not allowed to hide anything
    if (this.counts.clear) {
      camera(this.faceProg);
      attributes(this.faceProg, "faces", [["p", 3], ["n", 3], ["c", 3], ["f", 1], ["a", 1]], 11);
      gl.enable(gl.BLEND);
      gl.depthMask(false);
      gl.drawArrays(gl.TRIANGLES, this.counts.solid, this.counts.clear);
      gl.depthMask(true);
      gl.disable(gl.BLEND);
    }
  }

  // which face is under a point of the picture (x and y from -1 to 1)?
  pick(x, y) {
    if (!this.solid) return -1;
    const { R, U, T } = this.axes(), c = this.canvas;
    const fit = 0.92 / this.radius;
    const [sx, sy] = [fit * Math.min(1, c.clientHeight / c.clientWidth), fit * Math.min(1, c.clientWidth / c.clientHeight)];
    const o = [0, 1, 2].map((k) => this.centre[k] + (R[k] * x) / sx + (U[k] * y) / sy);
    const { pos, tris, face } = this.solid;
    let best = -1e30, hit = -1;
    for (let t = 0; t < tris.length; t += 3) {
      const [a, b, d] = [tris[t] * 3, tris[t + 1] * 3, tris[t + 2] * 3];
      // the triangle's corners in picture coordinates, relative to the point
      const p = [a, b, d].map((v) => {
        const q = [pos[v] - o[0], pos[v + 1] - o[1], pos[v + 2] - o[2]];
        return [q[0] * R[0] + q[1] * R[1] + q[2] * R[2], q[0] * U[0] + q[1] * U[1] + q[2] * U[2], q[0] * T[0] + q[1] * T[1] + q[2] * T[2]];
      });
      const side = (i, j) => p[i][0] * p[j][1] - p[j][0] * p[i][1];
      const [w0, w1, w2] = [side(1, 2), side(2, 0), side(0, 1)];
      const sum = w0 + w1 + w2;
      if (sum === 0 || (w0 < 0 || w1 < 0 || w2 < 0) === (w0 > 0 || w1 > 0 || w2 > 0)) continue;
      const depth = (w0 * p[0][2] + w1 * p[1][2] + w2 * p[2][2]) / sum;
      if (depth > best && (this.shown ? this.shown(face[t / 3]) : true)) [best, hit] = [depth, face[t / 3]];
    }
    return hit;
  }
}

// Which pieces each boolean keeps, as in the table in the text.
const KEPT = {
  union: (l) => l.endsWith("outside") || l === "a on, facing the same way",
  difference: (l) => l === "a outside" || l === "a on, facing the other way" || l === "b inside",
  intersection: (l) => l.endsWith("inside") || l === "a on, facing the same way",
  pieces: () => true,
};

const tidy = (x) => (Math.abs(x) >= 1000 ? Math.round(x).toLocaleString("en") : Number(x.toPrecision(7)).toString());

function sheet(el) {
  const canvas = el.querySelector("canvas");
  const source = el.querySelector(".src");
  const editable = source.tagName === "TEXTAREA";
  const template = editable ? source.value : source.textContent;
  const cell = (name) => el.querySelector(`[data-show="${name}"]`);
  let reply = null, op = el.dataset.op || "pieces";
  const view = new Viewer(canvas, (face) => {
    const about = cell("face");
    if (!about || !reply) return;
    const f = reply.solid.faces[face];
    about.textContent = f ? `${f.label ? f.label + ": " : ""}one face, a ${f.kind}${f.loops > 1 ? ` with ${f.loops - 1} hole${f.loops > 2 ? "s" : ""}` : ""}` : about.dataset.idle || "";
  });
  const css = () => getComputedStyle(canvas);
  const colour = (face) => {
    const label = reply.solid.faces[face].label;
    if (!label) return [...rgb(css().getPropertyValue("--face")), 1];
    const base = rgb(css().getPropertyValue(label.startsWith("a") ? "--a" : "--b"));
    return [...base, KEPT[op](label) ? 1 : 0.13];
  };
  view.shown = (face) => !reply.solid.faces[face].label || KEPT[op](reply.solid.faces[face].label);
  const paint = () => view.set(reply.solid, colour, { wire: el.dataset.mode === "mesh", mark: el.dataset.mark, keepView: true });
  const update = () => {
    let script = editable ? source.value : template;
    for (const input of el.querySelectorAll("input[data-var]")) {
      script = script.replaceAll(`{${input.dataset.var}}`, input.value);
      const out = input.parentElement.querySelector("output");
      if (out) out.textContent = input.value;
    }
    const answer = kernel.run(script);
    el.classList.toggle("failed", !answer.ok);
    const note = el.querySelector(".error");
    if (note) note.textContent = answer.ok ? "" : answer.error;
    if (!answer.ok) return;
    reply = answer;
    paint();
    const info = answer.info || {};
    const mesh = answer.solid;
    let meshVolume = 0;
    for (let t = 0; t < mesh.tris.length; t += 3) {
      const [a, b, c] = [mesh.tris[t] * 3, mesh.tris[t + 1] * 3, mesh.tris[t + 2] * 3], p = mesh.pos;
      meshVolume += (p[a] * (p[b + 1] * p[c + 2] - p[b + 2] * p[c + 1]) + p[a + 1] * (p[b + 2] * p[c] - p[b] * p[c + 2]) + p[a + 2] * (p[b] * p[c + 1] - p[b + 1] * p[c])) / 6;
    }
    const values = { verts: mesh.verts, ...info, triangles: mesh.tris.length / 3, meshVolume, pieces: mesh.faces.length, bytes: (answer.step || "").length };
    for (const out of el.querySelectorAll("[data-show]")) {
      if (out.dataset.show in values) out.textContent = tidy(values[out.dataset.show]);
    }
    const text = el.querySelector(".report");
    if (text) text.textContent = answer.report;
  };
  let timer;
  el.addEventListener("input", () => {
    clearTimeout(timer);
    timer = setTimeout(update, editable ? 350 : 30);
  });
  for (const button of el.querySelectorAll("button[data-op]")) {
    button.addEventListener("click", () => {
      op = button.dataset.op;
      el.querySelectorAll("button[data-op]").forEach((b) => b.setAttribute("aria-pressed", b === button));
      paint();
    });
  }
  for (const button of el.querySelectorAll("button[data-save]")) {
    button.addEventListener("click", () => {
      if (!reply || !reply.step) return;
      const link = document.createElement("a");
      link.href = URL.createObjectURL(new Blob([reply.step], { type: "model/step" }));
      link.download = "nanogon.step";
      link.click();
    });
  }
  for (const button of el.querySelectorAll("button[data-load]")) {
    button.addEventListener("click", () => {
      source.value = document.getElementById(button.dataset.load).textContent.trim();
      update();
    });
  }
  update();
  if (el.dataset.spin && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
    view.spin = true;
    const turn = () => {
      if (!view.spin) return;
      view.az += 0.0025;
      view.draw();
      requestAnimationFrame(turn);
    };
    requestAnimationFrame(turn);
  }
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => reply && paint());
}

kernel.load().then(
  () => {
    // set each figure up when it is about to scroll into view: a page of them at once would be slow to open
    const soon = new IntersectionObserver(
      (entries) => {
        for (const entry of entries.filter((e) => e.isIntersecting)) {
          soon.unobserve(entry.target);
          sheet(entry.target);
        }
      },
      { rootMargin: "600px" },
    );
    document.querySelectorAll("figure.sheet").forEach((el) => soon.observe(el));
  },
  (problem) => document.querySelectorAll("figure.sheet .error").forEach((el) => (el.textContent = `The kernel could not start in this browser: ${problem}`)),
);
