import fs from 'node:fs';
import path from 'node:path';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const chrome = process.env.CHROME_BIN || 'google-chrome';
const guides = [
  { code: 'EN', file: 'en', lang: 'en', breakBefore: 'Protecting file downloads', eyebrow: 'OPERATIONS GUIDE · ENGLISH', subtitle: 'A minimal IPv4 decision service for protecting expensive backend operations.', footer: 'How to install, integrate, operate, and protect file downloads' },
  { code: 'ES', file: 'es', lang: 'es', breakBefore: 'Protección de descargas de archivos', eyebrow: 'GUÍA DE OPERACIONES · ESPAÑOL', subtitle: 'Un servicio IPv4 mínimo para proteger operaciones costosas del backend.', footer: 'Instalación, integración, operación y protección de descargas' },
  { code: 'JA', file: 'ja', lang: 'ja', breakBefore: 'ファイルダウンロードの保護', eyebrow: '運用ガイド · 日本語', subtitle: '高コストなバックエンド処理を守る、最小構成の IPv4 判定サービス。', footer: 'インストール、連携、運用、ファイルダウンロード保護' },
  { code: 'KO', file: 'ko', lang: 'ko', breakBefore: '차단 웹훅', eyebrow: '운영 가이드 · 한국어', subtitle: '비용이 큰 백엔드 작업을 보호하는 최소 구성 IPv4 판단 서비스.', footer: '설치 · 연동 · 운영 · 파일 다운로드 보호' },
  { code: 'ZH_CN', file: 'zh-cn', lang: 'zh-CN', breakBefore: '阻止通知 Webhook', eyebrow: '运维指南 · 简体中文', subtitle: '用于保护高成本后端操作的精简 IPv4 决策服务。', footer: '安装、集成、运维与文件下载保护' },
];

const escapeHtml = (value) => value.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

function inline(value, sourceDir) {
  return escapeHtml(value)
    .replace(/!\[([^\]]*)\]\(([^)]+)\)/g, (_, alt, target) => `<img src="file://${path.resolve(sourceDir, target)}" alt="${alt}">`)
    .replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a href="$2">$1</a>')
    .replace(/`([^`]+)`/g, '<code>$1</code>')
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
}

function renderMarkdown(markdown, sourceDir, breakBefore) {
  const lines = markdown.split(/\r?\n/);
  const output = [];

  for (let index = 0; index < lines.length;) {
    const line = lines[index];
    if (!line.trim()) { index += 1; continue; }

    if (line.startsWith('```')) {
      const code = [];
      index += 1;
      while (index < lines.length && !lines[index].startsWith('```')) code.push(lines[index++]);
      index += 1;
      output.push(`<pre><code>${escapeHtml(code.join('\n'))}</code></pre>`);
      continue;
    }

    const heading = line.match(/^(#{1,3})\s+(.+)$/);
    if (heading) {
      const level = heading[1].length;
      const className = heading[2] === breakBefore ? ' class="page-break"' : '';
      output.push(`<h${level}${className}>${inline(heading[2], sourceDir)}</h${level}>`);
      index += 1;
      continue;
    }

    if (line.startsWith('> ')) {
      output.push(`<blockquote>${inline(line.slice(2), sourceDir)}</blockquote>`);
      index += 1;
      continue;
    }

    if (line.startsWith('- ')) {
      const items = [];
      while (index < lines.length && lines[index].startsWith('- ')) items.push(`<li>${inline(lines[index++].slice(2), sourceDir)}</li>`);
      output.push(`<ul>${items.join('')}</ul>`);
      continue;
    }

    if (line.startsWith('|') && index + 1 < lines.length && /^\|(?:\s*:?-+:?\s*\|)+$/.test(lines[index + 1])) {
      const split = (row) => row.slice(1, -1).split('|').map((cell) => cell.trim());
      const headers = split(line);
      const rows = [];
      index += 2;
      while (index < lines.length && lines[index].startsWith('|')) rows.push(split(lines[index++]));
      output.push(`<table><thead><tr>${headers.map((cell) => `<th>${inline(cell, sourceDir)}</th>`).join('')}</tr></thead><tbody>${rows.map((row) => `<tr>${row.map((cell) => `<td>${inline(cell, sourceDir)}</td>`).join('')}</tr>`).join('')}</tbody></table>`);
      continue;
    }

    const paragraph = [line.trim()];
    index += 1;
    while (index < lines.length && lines[index].trim() && !/^(#{1,3})\s|^```|^> |^- |^\|/.test(lines[index])) paragraph.push(lines[index++].trim());
    output.push(`<p>${inline(paragraph.join(' '), sourceDir)}</p>`);
  }

  return output.join('\n');
}

const styles = `
  @page { size: A4; margin: 11mm 16mm 12mm; }
  * { box-sizing: border-box; }
  html, body { margin: 0; padding: 0; }
  body { color: #14254c; font-family: "Noto Sans", "Noto Sans CJK KR", "Noto Sans CJK JP", sans-serif; font-size: 8.9pt; line-height: 1.38; }
  body.guide-es main { font-size: 8.7pt; line-height: 1.34; }
  .cover { background: linear-gradient(145deg, #102955 0%, #173f84 48%, #2e73e7 100%); color: white; height: 274mm; margin: 0; padding: 17mm 9mm 14mm; page-break-after: always; position: relative; }
  .cover .eyebrow { color: #c7d7f5; font-size: 10pt; letter-spacing: .18em; }
  .cover .hero { position: absolute; left: 9mm; right: 9mm; top: 73mm; }
  .cover h1 { border: 0; color: white; font-size: 43pt; line-height: 1; margin: 0 0 8mm; padding: 0; }
  .cover .subtitle { font-size: 18pt; line-height: 1.45; margin: 0; max-width: 135mm; }
  .cover .tags { display: flex; flex-wrap: wrap; gap: 3mm; margin-top: 18mm; }
  .cover .tag { border: 1px solid rgba(255,255,255,.5); border-radius: 999px; font-size: 8.5pt; padding: 2.2mm 5mm; }
  .cover .footer { bottom: 18mm; color: #c7d7f5; font-size: 8.5pt; left: 9mm; position: absolute; }
  main > h1, main > blockquote { display: none; }
  h2 { border-bottom: 1px solid #cbd8ee; break-after: avoid; color: #102955; font-size: 16.5pt; line-height: 1.2; margin: 5mm 0 2.3mm; padding-bottom: 1.3mm; }
  h2:first-of-type { margin-top: 0; }
  h2.page-break { break-before: page; margin-top: 0; }
  h3 { break-after: avoid; color: #173f84; font-size: 11.5pt; line-height: 1.25; margin: 3.8mm 0 1.6mm; }
  p { margin: 1.7mm 0; }
  a { color: #2167d9; text-decoration: none; }
  strong { color: #102955; }
  code { background: #edf3fc; border-radius: 3px; color: #163d7a; font-family: "Noto Sans Mono", monospace; font-size: .88em; padding: .3mm 1mm; }
  pre { background: #102955; border-radius: 5px; break-inside: avoid; color: #eef5ff; font-size: 7.8pt; line-height: 1.35; margin: 2mm 0; overflow-wrap: anywhere; padding: 2.5mm 3.5mm; white-space: pre-wrap; }
  pre code { background: transparent; color: inherit; padding: 0; }
  ul { margin: 1.5mm 0 2.3mm; padding-left: 6mm; }
  li { margin: .5mm 0; }
  table { border-collapse: collapse; break-inside: avoid; margin: 2.3mm 0; width: 100%; }
  th, td { border: 1px solid #cbd8ee; padding: 1.6mm 2.2mm; text-align: left; vertical-align: top; }
  th { background: #2c67cf; color: white; }
  tr:nth-child(even) td { background: #f2f6fc; }
  img { background: #f3f7fd; border-radius: 6px; display: block; margin: 3mm auto; max-height: 88mm; max-width: 100%; padding: 2.5mm; }
`;

fs.mkdirSync(path.join(root, 'docs', 'pdfs'), { recursive: true });
for (const guide of guides) {
  const sourcePath = path.join(root, 'docs', `HOW_TO_USE_${guide.code}.md`);
  const outputPath = path.join(root, 'docs', 'pdfs', `how-to-use-${guide.file}.pdf`);
  const htmlPath = path.join('/tmp', `ip4limit-${guide.file}-${process.pid}.html`);
  const content = renderMarkdown(fs.readFileSync(sourcePath, 'utf8'), path.dirname(sourcePath), guide.breakBefore);
  const cover = `<section class="cover"><div class="eyebrow">${guide.eyebrow}</div><div class="hero"><h1>ip4limit</h1><p class="subtitle">${guide.subtitle}</p><div class="tags"><span class="tag">Rust + Axum</span><span class="tag">Fixed window</span><span class="tag">Single server</span><span class="tag">Fail open</span></div></div><div class="footer">${guide.footer}</div></section>`;
  fs.writeFileSync(htmlPath, `<!doctype html><html lang="${guide.lang}"><head><meta charset="utf-8"><style>${styles}</style></head><body class="guide-${guide.file}">${cover}<main>${content}</main></body></html>`);
  const result = spawnSync(chrome, ['--headless', '--no-sandbox', '--disable-gpu', '--allow-file-access-from-files', `--user-data-dir=/tmp/ip4limit-pdf-${process.pid}`, '--no-pdf-header-footer', `--print-to-pdf=${outputPath}`, `file://${htmlPath}`], { encoding: 'utf8' });
  if (result.status !== 0) {
    process.stderr.write(result.stderr);
    process.exit(result.status ?? 1);
  }
}
