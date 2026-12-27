// Range les GLL des constructeurs dans `gll/`, que l'application lit en ligne :
//
//   node scripts/gll.mjs add "Ma marque" 17 ~/Downloads/dossier-des-gll
//   node scripts/gll.mjs check
//
// `add` crée `gll/<marque>/<version>/`, son manifest, et en fait la version proposée. `check`, lancé
// par la CI, vérifie que tout ce qui est annoncé est là, intact. Voir `gll/README.md`.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = process.env.GLL_ROOT ?? fileURLToPath(new URL("../gll", import.meta.url));
const FORMAT = 1;
/** Au-delà, GitHub refuse le fichier. */
const MAX_BYTES = 100 * 1000 * 1000;

const slug = (s) => s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
/** Sans la date ni le numéro de version : le même fichier garde son identifiant à la mise à jour. */
const stable = (name) => slug(name.replace(/\d{1,4}[_-]\d{1,2}[_-]\d{1,4}/g, " ").replace(/\bv\d+([._]\d+)*\b/gi, " ")) || slug(name);
const read = (file) => JSON.parse(fs.readFileSync(file, "utf8"));
const write = (file, value) => fs.writeFileSync(file, `${JSON.stringify(value, null, 2)}\n`);
const sha256 = (file) => crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
const top = path.join(ROOT, "manifest.json");
const folder = (brand, version) => path.join(ROOT, brand, version);

function add(name, version, from) {
  if (!name || !version || !from) throw new Error('il faut une marque, une version et un dossier : add "Ma marque" 17 dossier');
  const id = slug(name);
  if (!id || !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(version)) throw new Error("la version ne prend que des lettres, chiffres, points et tirets");
  const target = folder(id, version);
  if (fs.existsSync(target)) throw new Error(`${target} existe déjà : une version publiée ne change plus`);
  const found = fs.readdirSync(from, { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile() && /\.gll$/i.test(f.name) && !f.name.startsWith("."))
    .map((f) => path.join(f.parentPath, f.name))
    .sort((a, b) => path.basename(a).localeCompare(path.basename(b)));
  if (found.length === 0) throw new Error("aucun GLL dans ce dossier");

  const catalogue = read(top);
  const known = catalogue.brands.find((b) => b.id === id);
  const before = known ? read(path.join(folder(id, known.version), "manifest.json")).files : [];
  const ids = new Set();
  const files = found.map((source) => {
    const file = path.basename(source);
    const bytes = fs.statSync(source).size;
    if (bytes > MAX_BYTES) throw new Error(`« ${file} » dépasse ${MAX_BYTES / 1e6} Mo`);
    const [title, hash] = [file.replace(/\.gll$/i, ""), sha256(source)];
    const same = before.find((b) => b.sha256 === hash) ?? before.find((b) => b.id === stable(title));
    const own = [same?.id, stable(title), slug(title)].find((x) => x && !ids.has(x));
    if (!own) throw new Error(`deux fichiers s'appellent « ${title} »`);
    ids.add(own);
    return { source, id: own, name: title, file, bytes, sha256: hash };
  });

  fs.mkdirSync(target, { recursive: true });
  for (const f of files) fs.copyFileSync(f.source, path.join(target, f.file));
  write(path.join(target, "manifest.json"), { format: FORMAT, files: files.map(({ source: _, ...f }) => f) });
  const brands = [...catalogue.brands.filter((b) => b.id !== id), { id, name, version }].sort((a, b) => a.id.localeCompare(b.id));
  write(top, { ...catalogue, brands });

  console.log(`${name} ${version} : ${files.length} GLL, ${Math.round(files.reduce((n, f) => n + f.bytes, 0) / 1e6)} Mo`);
  if (!known) return;
  const old = new Map(before.map((b) => [b.id, b.sha256]));
  const say = (label, list) => list.length > 0 && console.log(`  ${label} : ${list.map((f) => `${f.name} [${f.id}]`).join(", ")}`);
  say("mis à jour", files.filter((f) => old.has(f.id) && old.get(f.id) !== f.sha256));
  say("nouveaux", files.filter((f) => !old.has(f.id)));
  say("disparus", before.filter((b) => !ids.has(b.id)));
  console.log("  Un « nouveau » qui remplace un « disparu » doit reprendre son id dans le manifest, sinon personne ne verra la mise à jour.");
}

function check() {
  const problems = [];
  const need = (ok, problem) => ok || problems.push(problem);
  const catalogue = read(top);
  need(catalogue.format === FORMAT, "gll/manifest.json : format inconnu");
  for (const { id, name, version } of catalogue.brands) {
    need(name && id === slug(id) && fs.existsSync(path.join(folder(id, version), "manifest.json")), `${id} ${version} : annoncé, mais sans manifest`);
  }
  const dirs = (at) => fs.readdirSync(at, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name);
  for (const brand of dirs(ROOT)) {
    need(catalogue.brands.some((b) => b.id === brand), `${brand} : absent de gll/manifest.json`);
    for (const version of dirs(path.join(ROOT, brand))) {
      const [at, label] = [folder(brand, version), `${brand}/${version}`];
      if (!fs.existsSync(path.join(at, "manifest.json"))) { problems.push(`${label} : manifest absent`); continue; }
      const { format, files } = read(path.join(at, "manifest.json"));
      need(format === FORMAT, `${label} : format inconnu`);
      need(new Set(files.map((f) => f.id)).size === files.length, `${label} : deux fois le même id`);
      const present = fs.readdirSync(at).filter((f) => f !== "manifest.json" && !f.startsWith("."));
      for (const f of present) need(files.some((x) => x.file === f), `${label} : « ${f} » n'est pas dans le manifest`);
      for (const f of files) {
        const file = path.join(at, f.file);
        if (!present.includes(f.file)) { problems.push(`${label} : « ${f.file} » manque`); continue; }
        need(f.id === slug(f.id) && f.name, `${label} : « ${f.file} » a un id ou un nom invalide`);
        const bytes = fs.statSync(file).size;
        need(bytes === f.bytes && bytes <= MAX_BYTES && sha256(file) === f.sha256, `${label} : « ${f.file} » n'est pas celui du manifest`);
      }
    }
  }
  if (problems.length > 0) throw new Error(problems.join("\n"));
  console.log(`${catalogue.brands.length} marque(s), tout est en place`);
}

const [command, ...rest] = process.argv.slice(2);
try {
  if (command === "add") add(...rest);
  else if (command === "check") check();
  else throw new Error("add ou check ?");
} catch (e) {
  console.error(e.message);
  process.exit(1);
}
