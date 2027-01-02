// Le même calcul que `cpu.rs` et `layer.rs`, une étape par fonction.

struct Plan {
    size: vec3<u32>,
    closed: u32,
    straight: f32,
    diagonal: f32,
    courant: f32,
    specials: u32,
    starts: vec3<u32>,
    edges: u32,
    gain: vec3<f32>,
    sources: u32,
    keep: vec3<f32>,
    signal_steps: u32,
    receivers: u32,
    lines: u32,
    probes: u32,
    every: u32,
}

@group(0) @binding(0) var<uniform> plan: Plan;
@group(0) @binding(1) var<storage, read_write> p: array<f32>;
@group(0) @binding(2) var<storage, read_write> d: array<f32>;
@group(0) @binding(3) var<storage, read> special: array<u32>;
@group(0) @binding(4) var<storage, read> links: array<f32>;
// Par point : avant, après, puis la mémoire des trois filtres.
@group(0) @binding(5) var<storage, read_write> memory: array<f32>;
@group(0) @binding(6) var<storage, read> losses: array<vec4<f32>>;
@group(0) @binding(7) var<storage, read> brake: array<f32>;
@group(0) @binding(8) var<storage, read> edge: array<u32>;
@group(0) @binding(9) var<storage, read_write> parts: array<f32>;
@group(0) @binding(10) var<storage, read_write> clock: array<u32>;
@group(0) @binding(11) var<storage, read> source: array<u32>;
@group(0) @binding(12) var<storage, read> signals: array<f32>;
@group(0) @binding(13) var<storage, read> receivers: array<u32>;
@group(0) @binding(14) var<storage, read> turns: array<vec2<f32>>;
@group(0) @binding(15) var<storage, read_write> sums: array<vec2<f32>>;
@group(0) @binding(16) var<storage, read> probes: array<u32>;
@group(0) @binding(17) var<storage, read_write> heard: array<f32>;

// Une liste trop longue pour une seule rangée de groupes continue sur la suivante.
fn item(id: vec3<u32>) -> u32 {
    return id.y * 4194240u + id.x;
}

fn offsets() -> array<i32, 18> {
    let y = i32(plan.size.x);
    let z = y * i32(plan.size.y);
    return array<i32, 18>(1, -1, y, -y, z, -z, 1 + y, -1 - y, 1 - y, y - 1, 1 + z, -1 - z, 1 - z, z - 1, y + z, -y - z, y - z, z - y);
}

@compute @workgroup_size(64)
fn walls(@builtin(global_invocation_id) id: vec3<u32>) {
    let s = item(id);
    if s >= plan.specials { return; }
    let node = special[s];
    let here = p[node];
    var at = offsets();
    var pull = 0.0;
    for (var i = 0u; i < 18u; i++) {
        pull += links[18u * s + i] * (p[u32(i32(node) + at[i])] - here);
    }
    memory[5u * s] = d[node];
    memory[5u * s + 1u] = d[node] + plan.courant * pull;
}

@compute @workgroup_size(64)
fn air(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = id + 1u;
    if any(at + 1u >= plan.size) { return; }
    let y = plan.size.x;
    let z = y * plan.size.y;
    let n = at.z * z + at.y * y + at.x;
    let near = p[n + 1u] + p[n - 1u] + p[n + y] + p[n - y] + p[n + z] + p[n - z];
    let far = p[n + 1u + y] + p[n - 1u - y] + p[n + 1u - y] + p[n - 1u + y]
        + p[n + 1u + z] + p[n - 1u - z] + p[n + 1u - z] + p[n - 1u + z]
        + p[n + y + z] + p[n - y - z] + p[n + y - z] + p[n - y + z];
    d[n] += plan.straight * near + plan.diagonal * far - (6.0 * plan.straight + 12.0 * plan.diagonal) * p[n];
}

@compute @workgroup_size(64)
fn walls_end(@builtin(global_invocation_id) id: vec3<u32>) {
    let s = item(id);
    if s >= plan.specials { return; }
    d[special[s]] = memory[5u * s + 1u];
}

@compute @workgroup_size(64)
fn edges(@builtin(global_invocation_id) id: vec3<u32>) {
    let e = item(id);
    if e >= plan.edges { return; }
    let node = edge[e];
    let here = p[node];
    var step = array<u32, 3>(1u, plan.size.x, plan.size.x * plan.size.y);
    var place = array<u32, 3>(node % plan.size.x, node / plan.size.x % plan.size.y, node / step[2]);
    var starts = array<u32, 3>(plan.starts.x, plan.starts.y, plan.starts.z);
    let low = plan.closed == 1u && place[2] == 1u;
    let base = 8u * e;
    var share = array<f32, 3>(parts[base], parts[base + 1u], here - parts[base] - parts[base + 1u]);
    var change = 0.0;
    for (var axis = 0u; axis < 3u; axis++) {
        let slow = brake[starts[axis] + place[axis]];
        var arrives = 0.0;
        for (var side = 0u; side < 2u; side++) {
            if low && axis == 2u && side == 0u { continue; }
            let next = select(node + step[axis], node - step[axis], side == 0u);
            let there = select(place[axis] + 1u, place[axis] - 1u, side == 0u);
            let straight = p[next] - here;
            var pull = 2.0 / 3.0 * straight;
            for (var o = 1u; o < 3u; o++) {
                let b = (axis + o) % 3u;
                if low && b == 2u {
                    pull += straight / 12.0;
                } else {
                    pull += (p[next - step[b]] - p[node - step[b]]) / 12.0;
                }
                pull += (p[next + step[b]] - p[node + step[b]]) / 12.0;
            }
            let half = 0.5 * (slow + brake[starts[axis] + there]);
            let i = base + 2u + 2u * axis + side;
            let flow = ((1.0 - half) * parts[i] + plan.courant * pull) / (1.0 + half);
            parts[i] = flow;
            arrives += flow;
        }
        let moved = (arrives - 2.0 * slow * share[axis]) / (1.0 + slow);
        change += moved;
        if axis < 2u { parts[base + axis] += moved; }
    }
    d[node] = change;
}

@compute @workgroup_size(64)
fn absorb(@builtin(global_invocation_id) id: vec3<u32>) {
    let s = item(id);
    if s >= plan.specials { return; }
    let loss = losses[s];
    if all(loss == vec4(0.0)) { return; }
    let node = special[s];
    let m = 5u * s;
    let before = memory[m];
    let kept = vec3(memory[m + 2u], memory[m + 3u], memory[m + 4u]);
    let drag = 0.5 * (loss.x + dot(loss.yzw, plan.gain));
    let change = (d[node] - drag * before - dot(loss.yzw, kept)) / (1.0 + drag);
    d[node] = change;
    let v = 0.5 * (change + before);
    let next = plan.gain * (plan.keep * (plan.gain * v + kept) - v);
    memory[m + 2u] = next.x;
    memory[m + 3u] = next.y;
    memory[m + 4u] = next.z;
}

@compute @workgroup_size(64)
fn play(@builtin(global_invocation_id) id: vec3<u32>) {
    let s = item(id);
    let step = clock[0];
    if s >= plan.sources || step >= plan.signal_steps { return; }
    d[source[s]] += signals[s * plan.signal_steps + step];
}

@compute @workgroup_size(64)
fn advance(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = id + 1u;
    if any(at + 1u >= plan.size) { return; }
    let n = (at.z * plan.size.y + at.y) * plan.size.x + at.x;
    p[n] += d[n];
}

@compute @workgroup_size(1)
fn tick() {
    clock[0] += 1u;
}

@compute @workgroup_size(64)
fn listen(@builtin(global_invocation_id) id: vec3<u32>) {
    let r = item(id);
    if r >= plan.receivers { return; }
    let v = p[receivers[r]];
    let row = (clock[0] / plan.every - 1u) * plan.lines;
    for (var i = 0u; i < plan.lines; i++) {
        sums[r * plan.lines + i] += v * turns[row + i];
    }
}

@compute @workgroup_size(64)
fn probe(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= plan.probes { return; }
    heard[id.x] = p[probes[id.x]];
}
