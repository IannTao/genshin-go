#!/usr/bin/env node
// Zero-dependency single-file bundler for docs/design preview pages.
// Usage: node docs/design/tools/bundle-inline.mjs <input.html> <output.html>
import fs from 'node:fs';
import path from 'node:path';
import vm from 'node:vm';

const MAX_BYTES = 512 * 1024;

function fail(message) {
  console.error('FAIL ' + message);
  process.exit(1);
}

function getAttr(attrs, name) {
  const re = new RegExp('(?:^|\\s)' + name + '\\s*=\\s*(?:"([^"]*)"|\'([^\']*)\'|([^\\s>]+))', 'i');
  const m = attrs.match(re);
  if (!m) return null;
  return m[1] != null ? m[1] : m[2] != null ? m[2] : m[3];
}

function isRemote(ref) {
  return /^(?:https?:)?\/\//i.test(ref) || /^data:/i.test(ref);
}

function resolveLocal(inputDir, ref, label) {
  if (isRemote(ref)) {
    fail(`external ${label} is not allowed: ${ref}`);
  }
  const abs = path.resolve(inputDir, ref);
  if (!fs.existsSync(abs)) {
    fail(`missing local ${label}: ${ref} (resolved ${abs})`);
  }
  return abs;
}

function escapeForInlineScript(code) {
  return code.replace(/<\/script/gi, '<\\/script');
}

function escapeForInlineStyle(css) {
  return css.replace(/<\/style/gi, '<\\/style');
}

function inlineHtml(inputFile) {
  const inputDir = path.dirname(path.resolve(inputFile));
  let html = fs.readFileSync(inputFile, 'utf8');

  html = html.replace(/<link\b([^>]*)>/gi, (full, attrs) => {
    const rel = getAttr(attrs, 'rel');
    const href = getAttr(attrs, 'href');
    if (!rel || !/\bstylesheet\b/i.test(rel) || !href) return full;
    const abs = resolveLocal(inputDir, href, 'stylesheet');
    const css = fs.readFileSync(abs, 'utf8');
    return `<style>\n/* inlined ${href} */\n${escapeForInlineStyle(css)}\n</style>`;
  });

  html = html.replace(/<script\b([^>]*)>([\s\S]*?)<\/script>/gi, (full, attrs, body) => {
    const src = getAttr(attrs, 'src');
    if (!src) return full;
    const abs = resolveLocal(inputDir, src, 'script');
    const js = fs.readFileSync(abs, 'utf8');
    return `<script>\n/* inlined ${src} */\n${escapeForInlineScript(js)}\n</script>`;
  });

  return html;
}

function validate(html) {
  const checks = [];
  const add = (name, ok, detail) => checks.push({ name, ok, detail });
  const bytes = Buffer.byteLength(html, 'utf8');

  add('single file < 512 KB', bytes < MAX_BYTES, `${bytes} bytes`);
  add('zero 100vh', !/100vh/i.test(html), '');
  add('zero http:// or https://', !/https?:\/\//i.test(html), '');
  add('zero <img', !/<img/i.test(html), '');
  add('zero box-shadow or drop-shadow', !/(?:box-shadow|drop-shadow)/i.test(html), '');

  let rootOverride = false;
  const rootBlocks = html.match(/:root\b[^{]*\{[^}]*\}/gi) || [];
  for (const block of rootBlocks) {
    if (/(?<![\w-])--(?:background|foreground|card|border|accent|primary|muted)\s*:/i.test(block)) {
      rootOverride = true;
      break;
    }
  }
  if (/:root\b[^{]*\{[^}]*--(?:background|foreground|card|border|accent|primary|muted)\s*:/i.test(html)) rootOverride = true;
  add('zero :root host variable override', !rootOverride, rootBlocks.length ? `${rootBlocks.length} :root block(s) scanned` : '');

  const scripts = [];
  const scriptRe = /<script\b[^>]*>([\s\S]*?)<\/script>/gi;
  let match;
  while ((match = scriptRe.exec(html))) scripts.push(match[1]);
  let scriptOk = true;
  let scriptDetail = `${scripts.length} inline script(s) checked via vm.Script`;
  scripts.forEach((code, index) => {
    try {
      new vm.Script(code, { filename: `inline-script-${index + 1}.js` });
    } catch (err) {
      scriptOk = false;
      scriptDetail = `inline script #${index + 1} syntax error: ${err.message}`;
    }
  });
  add('inline script syntax (vm.Script)', scriptOk, scriptDetail);

  return { bytes, checks };
}

function main() {
  const args = process.argv.slice(2);
  if (args.length !== 2) {
    fail('usage: node docs/design/tools/bundle-inline.mjs <input.html> <output.html>');
  }
  const inputFile = path.resolve(args[0]);
  const outputFile = path.resolve(args[1]);
  if (!fs.existsSync(inputFile)) fail(`input not found: ${inputFile}`);
  if (inputFile === outputFile) fail('output must differ from input');

  const html = inlineHtml(inputFile);
  const { bytes, checks } = validate(html);
  const failures = checks.filter((c) => !c.ok);

  console.log(`Input : ${inputFile}`);
  console.log(`Output: ${outputFile}`);
  for (const check of checks) {
    console.log(`${check.ok ? 'PASS' : 'FAIL'}  ${check.name}${check.detail ? ' (' + check.detail + ')' : ''}`);
  }
  if (failures.length) {
    console.error(`Bundle rejected: ${failures.length} check(s) failed.`);
    process.exit(1);
  }

  fs.mkdirSync(path.dirname(outputFile), { recursive: true });
  fs.writeFileSync(outputFile, html, 'utf8');
  console.log(`Bundle OK: ${bytes} bytes (${(bytes / 1024).toFixed(1)} KB)`);
}

main();
