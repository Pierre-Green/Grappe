// Range ce que l'application propose en ligne : les GLL des constructeurs dans `gll/`, les graines
// (`.grain`, des pièces entières) dans `grains/`. Les deux dossiers ont la même structure. Les projets
// d'exemple sont dans `projects/`, sans marque ni version.
//
//   node scripts/online.mjs gll add "Ma marque" 17 ~/Downloads/dossier-des-gll
//   node scripts/online.mjs grains add "Ma marque" 1.0 ~/Downloads/dossier-des-graines
//   node scripts/online.mjs gll describe
//   node scripts/online.mjs projects describe
//   node scripts/online.mjs check
//
// `add` crée `<dossier>/<marque>/<version>/`, son manifest, et en fait la version proposée.
// `describe` relit ce que contiennent les fichiers proposés. `check`, lancé par la CI, vérifie que
// tout ce qui est annoncé est là, intact ; sans dossier, dans les trois. `projects describe` annonce les
// projets du dossier tels qu'ils sont. Voir `gll/README.md`, `grains/README.md` et `projects/README.md`.

import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

/** Ce que range chaque dossier, et la commande de `grappe-cli` qui le lit. */
const SHELVES = {
  gll: { extension: ".gll", label: "GLL", reader: ["gll", "--"] },
  grains: { extension: ".grain", label: "graine(s)", reader: ["parts", "--", "describe"] },
};
const FORMAT = 1;
/** Au-delà, GitHub refuse le fichier. */
const MAX_BYTES = 100 * 1000 * 1000;

const slug = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
/** Sans la date ni le numéro de version : le même fichier garde son identifiant à la mise à jour. */
const stable = (name) => slug(name.replace(/\d{1,4}[_-]\d{1,2}[_-]\d{1,4}/g, " ").replace(/\bv\d+([._]\d+)*\b/gi, " ")) || slug(name);
const read = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const write = (file, value) => fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
/** Un modèle par ligne : on relit mieux ce qui change. */
const writeFiles = (file, value) => {
  const lines = [];
  const text = JSON.stringify(value, (key, v) => (key === "models" ? v.map((m) => `@${lines.push(JSON.stringify(m)) - 1}@`) : v), 2);
  fs.writeFileSync(file, `${text.replace(/"@(\d+)@"/g, (_, i) => lines[i])}\n`);
};
const sha256 = (file) => crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
const plainName = (file) => file.slice(0, -path.extname(file).length);
/** Le nom affiché : ni référence, ni date, ni version, ni la marque, écrite juste au-dessus. */
function title(file, brand) {
  const aimed = plainName(file)
    .replace(/^\d+(\.\d+)+_[A-Z]_\d+_/, "")
    .replace(/_ease$/i, "")
    .replace(/\d{1,4}[_-]\d{1,2}[_-]\d{1,4}/g, " ")
    .replace(/(\d+)h\s*x?\s*(\d+)v\b/i, " $1° × $2°")
    .replace(/_/g, " ").replace(/\bV\d+(\.\d+)*\b/g, " ")
    .replace(/^\w+ SERIES /, "").replace(/ Hi Res\b/, "");
  const bare = aimed.toLowerCase().startsWith(`${brand.toLowerCase()} `) ? aimed.slice(brand.length) : aimed;
  const clean = bare.replace(/\s+/g, " ").trim();
  return /[A-Z]/.test(clean) ? clean : clean.toUpperCase();
}

/** Ce que Grappe lit dans chaque fichier. */
function described(reader, files) {
  const manifest = fileURLToPath(new URL("../Cargo.toml", import.meta.url));
  const args = ["run", "--release", "--quiet", "--manifest-path", manifest, "-p", "grappe-cli", "--bin", ...reader, ...files];
  const out = execFileSync("cargo", args, { encoding: "utf8", maxBuffer: 1 << 26, stdio: ["ignore", "pipe", "inherit"] });
  return out.trim().split("\n").map((line) => JSON.parse(line));
}

function open(shelf) {
  const { extension, label, reader } = SHELVES[shelf];
  const ROOT = fileURLToPath(new URL(`../${shelf}`, import.meta.url));

  /** Les modèles et les bumpers de chacun, et les barres des graines, lus par Grappe. */
  const contents = (files) => described(reader, files);
  const top = path.join(ROOT, "manifest.json");
  const folder = (brand, version) => path.join(ROOT, brand, version);

  function add(name, version, from) {
    if (!name || !version || !from) throw new Error('il faut une marque, une version et un dossier : add "Ma marque" 17 dossier');
    const id = slug(name);
    if (!id || !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(version)) throw new Error("la version ne prend que des lettres, chiffres, points et tirets");
    const target = folder(id, version);
    if (fs.existsSync(target)) throw new Error(`${target} existe déjà : une version publiée ne change plus`);
    const found = fs.readdirSync(from, { recursive: true, withFileTypes: true })
      .filter((f) => f.isFile() && path.extname(f.name).toLowerCase() === extension && !f.name.startsWith("."))
      .map((f) => path.join(f.parentPath, f.name))
      .sort((a, b) => path.basename(a).localeCompare(path.basename(b)));
    if (found.length === 0) throw new Error(`aucun fichier ${extension} dans ce dossier`);

    const catalogue = read(top);
    const known = catalogue.brands.find((b) => b.id === id);
    const before = known ? read(path.join(folder(id, known.version), "manifest.json")).files : [];
    const ids = new Set();
    const files = found.map((source) => {
      const file = path.basename(source);
      const bytes = fs.statSync(source).size;
      if (bytes > MAX_BYTES) throw new Error(`« ${file} » dépasse ${MAX_BYTES / 1e6} Mo`);
      const [plain, hash] = [plainName(file), sha256(source)];
      const same = before.find((b) => b.sha256 === hash) ?? before.find((b) => b.id === stable(plain));
      const own = [same?.id, stable(plain), slug(plain)].find((x) => x && !ids.has(x));
      if (!own) throw new Error(`deux fichiers s'appellent « ${plain} »`);
      ids.add(own);
      return { source, id: own, name: same?.name ?? title(file, name), file, bytes, sha256: hash };
    });
    contents(files.map((f) => f.source)).forEach((c, i) => Object.assign(files[i], c));

    fs.mkdirSync(target, { recursive: true });
    for (const f of files) fs.copyFileSync(f.source, path.join(target, f.file));
    writeFiles(path.join(target, "manifest.json"), { format: FORMAT, files: files.map(({ source: _, ...f }) => f) });
    const brands = [...catalogue.brands.filter((b) => b.id !== id), { id, name, version }].sort((a, b) => a.id.localeCompare(b.id));
    write(top, { ...catalogue, brands });

    console.log(`${name} ${version} : ${files.length} ${label}, ${Math.round(files.reduce((n, f) => n + f.bytes, 0) / 1e6)} Mo`);
    if (!known) return;
    const old = new Map(before.map((b) => [b.id, b.sha256]));
    const say = (label, list) => list.length > 0 && console.log(`  ${label} : ${list.map((f) => `${f.name} [${f.id}]`).join(", ")}`);
    say("mis à jour", files.filter((f) => old.has(f.id) && old.get(f.id) !== f.sha256));
    say("nouveaux", files.filter((f) => !old.has(f.id)));
    say("disparus", before.filter((b) => !ids.has(b.id)));
    console.log("  Un « nouveau » qui remplace un « disparu » doit reprendre son id dans le manifest, sinon personne ne verra la mise à jour.");
  }

  /** Relit les GLL proposés, et refait leurs noms. */
  function describe() {
    for (const { id, name, version } of read(top).brands) {
      const file = path.join(folder(id, version), "manifest.json");
      const { format, files } = read(file);
      const found = contents(files.map((f) => path.join(folder(id, version), f.file)));
      writeFiles(file, { format, files: files.map((f, i) => ({ ...f, name: title(f.file, name), ...found[i] })) });
      console.log(`${name} ${version} : ${files.length} ${label}, contenu relu`);
    }
  }

  function check() {
    const problems = [];
    const need = (ok, problem) => ok || problems.push(problem);
    const catalogue = read(top);
    need(catalogue.format === FORMAT, `${shelf}/manifest.json : format inconnu`);
    for (const { id, name, version } of catalogue.brands) {
      need(name && id === slug(id) && fs.existsSync(path.join(folder(id, version), "manifest.json")), `${id} ${version} : annoncé, mais sans manifest`);
    }
    const dirs = (at) => fs.readdirSync(at, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name);
    for (const brand of dirs(ROOT)) {
      need(catalogue.brands.some((b) => b.id === brand), `${brand} : absent de ${shelf}/manifest.json`);
      for (const version of dirs(path.join(ROOT, brand))) {
        const [at, here] = [folder(brand, version), `${shelf}/${brand}/${version}`];
        if (!fs.existsSync(path.join(at, "manifest.json"))) { problems.push(`${here} : manifest absent`); continue; }
        const { format, files } = read(path.join(at, "manifest.json"));
        need(format === FORMAT, `${here} : format inconnu`);
        need(new Set(files.map((f) => f.id)).size === files.length, `${here} : deux fois le même id`);
        const present = fs.readdirSync(at).filter((f) => f !== "manifest.json" && !f.startsWith("."));
        for (const f of present) need(files.some((x) => x.file === f), `${here} : « ${f} » n'est pas dans le manifest`);
        if (catalogue.brands.some((b) => b.id === brand && b.version === version)) {
          // Une graine peut ne contenir que de l'accroche.
          const blank = files.filter((f) => !f.models?.length && !f.bumpers && !f.bars);
          need(blank.length === 0, `${here} : contenu inconnu, lance « describe » (${blank.map((f) => f.file).join(", ")})`);
          need(new Set(files.map((f) => f.name)).size === files.length, `${here} : deux fois le même nom`);
        }
        for (const f of files) {
          const file = path.join(at, f.file);
          if (!present.includes(f.file)) { problems.push(`${here} : « ${f.file} » manque`); continue; }
          need(f.id === slug(f.id) && f.name, `${here} : « ${f.file} » a un id ou un nom invalide`);
          const bytes = fs.statSync(file).size;
          need(bytes === f.bytes && bytes <= MAX_BYTES && sha256(file) === f.sha256, `${here} : « ${f.file} » n'est pas celui du manifest`);
        }
      }
    }
    if (problems.length > 0) throw new Error(problems.join("\n"));
    console.log(`${shelf} : ${catalogue.brands.length} marque(s), tout est en place`);
  }

  return { add, describe, check };
}

/** Les projets d'exemple : un seul dossier, qu'on retouche dans l'application. */
function openProjects() {
  const ROOT = fileURLToPath(new URL("../projects", import.meta.url));
  const top = path.join(ROOT, "manifest.json");
  // macOS décompose les accents dans les noms de fichiers ; git et GitHub, non.
  const present = () => fs.readdirSync(ROOT).filter((f) => f.endsWith(".grappe") && !f.startsWith(".")).map((f) => f.normalize("NFC")).sort((a, b) => a.localeCompare(b, "fr"));
  const size = (file) => fs.statSync(path.join(ROOT, file)).size;

  /** Garde le nom et la description écrits à la main, et l'ordre. */
  function describe() {
    const before = fs.existsSync(top) ? read(top).files : [];
    const here = present();
    const known = before.map((f) => f.file).filter((f) => here.includes(f));
    const names = [...known, ...here.filter((f) => !known.includes(f))];
    const found = described(["projects", "--"], names.map((f) => path.join(ROOT, f)));
    const files = names.map((file, i) => {
      const { name = plainName(file), description = "" } = before.find((f) => f.file === file) ?? {};
      return { id: slug(plainName(file)), name, description, file, bytes: size(file), sha256: sha256(path.join(ROOT, file)), ...found[i] };
    });
    write(top, { format: FORMAT, files });
    console.log(`projects : ${files.length} exemple(s)`);
    for (const f of files.filter((f) => !f.description)) console.log(`  « ${f.name} » : écris sa description dans projects/manifest.json`);
  }

  function check() {
    const problems = [];
    const need = (ok, problem) => ok || problems.push(problem);
    const { format, files } = read(top);
    need(format === FORMAT, "projects/manifest.json : format inconnu");
    need(new Set(files.map((f) => f.id)).size === files.length, "projects : deux fois le même id");
    const here = present();
    for (const f of here) need(files.some((x) => x.file === f), `projects : « ${f} » n'est pas dans le manifest, lance « projects describe »`);
    for (const f of files) {
      if (!here.includes(f.file)) { problems.push(`projects : « ${f.file} » manque`); continue; }
      need(f.id === slug(f.id) && f.name && f.description, `projects : « ${f.file} » n'a pas de nom ou de description`);
      need(f.bytes <= MAX_BYTES, `projects : « ${f.file} » dépasse ${MAX_BYTES / 1e6} Mo`);
      need(size(f.file) === f.bytes && sha256(path.join(ROOT, f.file)) === f.sha256, `projects : « ${f.file} » a changé, lance « projects describe »`);
    }
    if (problems.length > 0) throw new Error(problems.join("\n"));
    console.log(`projects : ${files.length} exemple(s), tout est en place`);
  }

  return { describe, check };
}

const [first, ...rest] = process.argv.slice(2);
try {
  if (first === "check") [...Object.keys(SHELVES).map(open), openProjects()].forEach((shelf) => shelf.check());
  else if (first !== "projects" && !Object.hasOwn(SHELVES, first)) throw new Error("gll, grains ou projects, puis add, describe ou check ?");
  else {
    const [command, ...args] = rest;
    const shelf = first === "projects" ? openProjects() : open(first);
    if (!Object.hasOwn(shelf, command)) throw new Error(`${Object.keys(shelf).join(", ")} ?`);
    shelf[command](...args);
  }
} catch (e) {
  console.error(e.message);
  process.exit(1);
}
