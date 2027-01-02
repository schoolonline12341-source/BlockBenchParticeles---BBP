#!/usr/bin/env bash
# Differential contract test: run the Node core and the Rust core on the
# same CLI vectors and compare their --json envelopes.
set -u

ROOT="$(cd "$(dirname "$0")" && pwd)"
NODE_CLI="$ROOT/../bedrock-particles/src/main.js"
RUST_CLI="$ROOT/target/debug/bedrock-particles"
FIXTURES="$ROOT/fixtures"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT

export PATH="$HOME/.local/rust/bin:$PATH"
export RUSTFLAGS="-C link-self-contained=off -C link-arg=-fuse-ld=bfd"

pass=0
fail=0
fail_names=()

# diff_case <label> <node-args...> -- <rust-args...>
diff_case() {
    local label="$1"; shift
    local node_args=()
    local rust_args=()
    local mode=node
    for a in "$@"; do
        if [ "$a" = "--" ]; then mode=rust; continue; fi
        if [ "$mode" = node ]; then node_args+=("$a"); else rust_args+=("$a"); fi
    done
    local node_out rust_out
    node "$NODE_CLI" "${node_args[@]}" --json > "$WORK/node.out" 2>"$WORK/node.err"
    local node_code=$?
    "$RUST_CLI" "${rust_args[@]}" --json > "$WORK/rust.out" 2>"$WORK/rust.err"
    local rust_code=$?

    if [ "$node_code" != "$rust_code" ]; then
        echo "FAIL[$label] exit codes differ: node=$node_code rust=$rust_code"
        echo "  node: $(head -c 300 "$WORK/node.out")"
        echo "  rust: $(head -c 300 "$WORK/rust.out")"
        fail=$((fail+1)); fail_names+=("$label"); return
    fi

    # Normalize per-CLI paths (project dirs, output files) before comparing,
    # and sort "files" arrays (directory read order is OS-dependent).
    local norm_node norm_rust
    norm_node=$(python3 -c "
import json
try:
    d=json.load(open('$WORK/node.out'))
    s=json.dumps(d)
    s=s.replace('$WORK/node', '@P').replace('$WORK/rust', '@P')
    d=json.loads(s)
    def sort_files(o):
        if isinstance(o, dict):
            for k, v in o.items():
                if k == 'files' and isinstance(v, list):
                    o[k] = sorted(v)
                else:
                    sort_files(v)
        elif isinstance(o, list):
            for v in o:
                sort_files(v)
    sort_files(d)
    print(json.dumps(d, sort_keys=True, indent=2))
except Exception:
    print(open('$WORK/node.out').read())
")
    norm_rust=$(python3 -c "
import json
try:
    d=json.load(open('$WORK/rust.out'))
    s=json.dumps(d)
    s=s.replace('$WORK/node', '@P').replace('$WORK/rust', '@P')
    d=json.loads(s)
    def sort_files(o):
        if isinstance(o, dict):
            for k, v in o.items():
                if k == 'files' and isinstance(v, list):
                    o[k] = sorted(v)
                else:
                    sort_files(v)
        elif isinstance(o, list):
            for v in o:
                sort_files(v)
    sort_files(d)
    print(json.dumps(d, sort_keys=True, indent=2))
except Exception:
    print(open('$WORK/rust.out').read())
")
    if ! diff -q <(echo "$norm_node") <(echo "$norm_rust") >/dev/null 2>&1; then
        echo "FAIL[$label] output differs"
        echo "  node: $(head -c 400 "$WORK/node.out")"
        echo "  rust: $(head -c 400 "$WORK/rust.out")"
        fail=$((fail+1)); fail_names+=("$label"); return
    fi
    pass=$((pass+1))
}

# prepare <node-proj> <rust-proj> <cmd-with-{P}-placeholder...>
# Initializes a project in each CLI's dir, then runs the given command
# twice (once per CLI), substituting {P} with each CLI's project dir.
prepare() {
    local np="$1" rp="$2"; shift 2
    rm -rf "$np" "$rp"
    node "$NODE_CLI" pack init "$np" --name testpack --json >/dev/null 2>&1
    "$RUST_CLI" pack init "$rp" --name testpack --json >/dev/null 2>&1
    local node_args=() rust_args=()
    for a in "$@"; do
        node_args+=("${a//\{P\}/$np}")
        rust_args+=("${a//\{P\}/$rp}")
    done
    node "$NODE_CLI" "${node_args[@]}" --json >/dev/null 2>&1
    "$RUST_CLI" "${rust_args[@]}" --json >/dev/null 2>&1
}

# ---- molang validate -----------------------------------------------------
diff_case "molang-ok" molang validate "math.clamp(this.age, 1, 10) + q.lifetime * 0.5" -- molang validate "math.clamp(this.age, 1, 10) + q.lifetime * 0.5"
diff_case "molang-bad" molang validate "math.clamp(this.age, 1, 10" -- molang validate "math.clamp(this.age, 1, 10"
diff_case "molang-unknown-fn" molang validate "my_function(1, 2)" -- molang validate "my_function(1, 2)"

# ---- capabilities / schema ----------------------------------------------
diff_case "capabilities" capabilities -- capabilities
diff_case "schema-components" schema components -- schema components
diff_case "schema-blueprint" schema blueprint -- schema blueprint
diff_case "schema-envelope" schema envelope -- schema envelope
diff_case "schema-cli" schema cli -- schema cli

# ---- project lifecycle --------------------------------------------------
NP="$WORK/node-proj"; RP="$WORK/rust-proj"
prepare "$NP" "$RP" pack init "{P}" --name testpack --description "diff test"
diff_case "pack-show" pack show --project "$NP" -- pack show --project "$RP"

# particle new (stateful, separate projects)
prepare "$NP" "$RP" particle new "example:basic" --material particles_add --texture textures/particle/texture.png --project "{P}"
diff_case "particle-show" particle show "example:basic" --project "$NP" -- particle show "example:basic" --project "$RP"
diff_case "particle-validate" particle validate "example:basic" --project "$NP" -- particle validate "example:basic" --project "$RP"
diff_case "pack-validate" pack validate --project "$NP" -- pack validate --project "$RP"
diff_case "emitter-show" emitter show "example:basic" --project "$NP" -- emitter show "example:basic" --project "$RP"
diff_case "appearance-show" appearance show "example:basic" --project "$NP" -- appearance show "example:basic" --project "$RP"

# ---- component ops ------------------------------------------------------
NP="$WORK/node-comp"; RP="$WORK/rust-comp"
prepare "$NP" "$RP" particle new "example:basic" --material particles_add --texture textures/particle/texture.png --project "{P}"
diff_case "component-add" component add "example:basic" "minecraft:particle_appearance_disc" --set '{"radius":0.5,"thickness":0.1}' --project "$NP" -- component add "example:basic" "minecraft:particle_appearance_disc" --set '{"radius":0.5,"thickness":0.1}' --project "$RP"
diff_case "component-show" component show "example:basic" "minecraft:particle_appearance_disc" --project "$NP" -- component show "example:basic" "minecraft:particle_appearance_disc" --project "$RP"
diff_case "component-set" component set "example:basic" "minecraft:particle_appearance_disc" --set '{"radius":1.0,"thickness":0.2}' --project "$NP" -- component set "example:basic" "minecraft:particle_appearance_disc" --set '{"radius":1.0,"thickness":0.2}' --project "$RP"
diff_case "component-remove" component remove "example:basic" "minecraft:particle_appearance_disc" --project "$NP" -- component remove "example:basic" "minecraft:particle_appearance_disc" --project "$RP"

# ---- emitter ops --------------------------------------------------------
NP="$WORK/node-emit"; RP="$WORK/rust-emit"
prepare "$NP" "$RP" particle new "example:basic" --material particles_add --texture textures/particle/texture.png --project "{P}"
diff_case "emitter-set-rate" emitter set-rate "example:basic" --mode instant --num-particles 16 --project "$NP" -- emitter set-rate "example:basic" --mode instant --num-particles 16 --project "$RP"
diff_case "emitter-set-lifetime" emitter set-lifetime "example:basic" --mode looping --active-time 2 --delay-time 1 --project "$NP" -- emitter set-lifetime "example:basic" --mode looping --active-time 2 --delay-time 1 --project "$RP"
diff_case "emitter-set-shape" emitter set-shape "example:basic" --shape sphere --radius 2.5 --offset "0,1,0" --project "$NP" -- emitter set-shape "example:basic" --shape sphere --radius 2.5 --offset "0,1,0" --project "$RP"

# ---- appearance ops -----------------------------------------------------
NP="$WORK/node-app"; RP="$WORK/rust-app"
prepare "$NP" "$RP" particle new "example:basic" --material particles_add --texture textures/particle/texture.png --project "{P}"
diff_case "appearance-set-size" appearance set-size "example:basic" --size "0.25,0.35" --project "$NP" -- appearance set-size "example:basic" --size "0.25,0.35" --project "$RP"
diff_case "appearance-set-billboard" appearance set-billboard "example:basic" --facing lookat_xyz --project "$NP" -- appearance set-billboard "example:basic" --facing lookat_xyz --project "$RP"
diff_case "appearance-set-uv" appearance set-uv "example:basic" --uv "0,0" --uv-size "8,8" --tex-width 128 --tex-height 128 --project "$NP" -- appearance set-uv "example:basic" --uv "0,0" --uv-size "8,8" --tex-width 128 --tex-height 128 --project "$RP"
diff_case "appearance-set-color" appearance set-color "example:basic" --color '[1, 0.5, 0.25, 1]' --project "$NP" -- appearance set-color "example:basic" --color '[1, 0.5, 0.25, 1]' --project "$RP"

# ---- import / export ----------------------------------------------------
NP="$WORK/node-io"; RP="$WORK/rust-io"
prepare "$NP" "$RP" particle new "example:basic" --material particles_add --texture textures/particle/texture.png --project "{P}"
diff_case "import-particle" import particle "$FIXTURES/sphere_shape.json" --project "$NP" -- import particle "$FIXTURES/sphere_shape.json" --project "$RP"
diff_case "import-particle-rename" import particle "$FIXTURES/motion_linear.json" --identifier "example:motion_linear" --project "$NP" -- import particle "$FIXTURES/motion_linear.json" --identifier "example:motion_linear" --project "$RP"
diff_case "export-particle" export particle "example:basic" --output "$WORK/node-export.json" --project "$NP" -- export particle "example:basic" --output "$WORK/rust-export.json" --project "$RP"
diff_case "pack-export" pack export --output "$WORK/node-pack-out" --project "$NP" -- pack export --output "$WORK/rust-pack-out" --project "$RP"

# ---- build from blueprint ----------------------------------------------
BP="$WORK/blueprint.json"
cat > "$BP" <<'EOF'
{
  "identifier": "example:built",
  "material": "particles_add",
  "texture": "textures/particle/texture.png",
  "emitter": {
    "rate": { "mode": "steady", "spawn_rate": 12, "max_particles": 50 },
    "lifetime": { "mode": "looping", "active_time": 2, "delay_time": 1 },
    "shape": { "shape": "box", "offset": [0, 0, 0], "half_dimensions": [1, 1, 1] }
  },
  "particle": {
    "lifetime": { "mode": "expression", "max_lifetime": 1.5 },
    "speed": 2.0,
    "motion": { "linear_acceleration": [0, -0.5, 0], "linear_drag_coefficient": 0.1 },
    "spin": { "rotation_rate": 45 }
  },
  "appearance": {
    "size": "0.2,0.2",
    "facing_camera_mode": "lookat_xyz",
    "uv": { "texture_width": 64, "texture_height": 64, "uv": [0, 0], "uv_size": [4, 4] },
    "color": [1, 0.5, 0.25, 1]
  }
}
EOF
diff_case "build-output" build --blueprint "$BP" --output "$WORK/node-built.json" -- build --blueprint "$BP" --output "$WORK/rust-built.json"

# ---- fixture validation parity ------------------------------------------
for f in sphere_shape motion_linear disc_shape emitter_rate_manual; do
    NP="$WORK/node-fx-$f"; RP="$WORK/rust-fx-$f"
    prepare "$NP" "$RP" import particle "$FIXTURES/$f.json" --project "{P}"
    diff_case "fixture-$f" particle validate "example:${f}" --project "$NP" -- particle validate "example:${f}" --project "$RP"
done

echo ""
echo "=== differential results: $pass passed, $fail failed ==="
if [ "$fail" -gt 0 ]; then
    printf 'failed: %s\n' "${fail_names[@]}"
    exit 1
fi
exit 0
