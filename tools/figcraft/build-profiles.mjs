import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(62000);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Profil & Alias', 'Gatewhy — Profil & Alias (1440)');
  const b = builder(client, frameId);
  await shell(b, 'MODEL', { aggregate: true });

  await b.text('Profil & Alias', 48, 148, { size: 56, weight: 600 });
  await b.text('Satu provider, banyak kunci. Satu model, banyak alias. Default tinggal di profil model; tiap alias menimpa hanya yang perlu.', 48, 228, { size: 13, fill: INK_DIM, w: 760 });
  await b.text('TAHAP 7A · ADR-0010 · RANTAI GLOBAL < PROVIDER < MODEL < ALIAS < DEPLOYMENT', 48, 292, { size: 11, ls: '18%', fill: INK_FAINT });

  // ---- Provider profiles (shared base_url + key pools) ----
  await b.text('PROVIDER BERBAGI', 48, 338, { size: 15, weight: 600, ls: '24%' });
  await b.text('POOL BERSAMA PER PROFIL — COOLDOWN BERLAKU LINTAS ALIAS', 880, 342, { size: 11, ls: '16%', fill: INK_FAINT });
  let y = 378;
  const cols = [['PROFIL', 62], ['BASE URL', 300], ['KEYS', 660], ['BEBAN', 840], ['STATUS', 1030], ['ALIAS', 1232]];
  for (const [t, x] of cols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, y + 22, 1344, 1, { fill: HAIR });
  y += 34;
  const providers = [
    { name: 'main', url: 'https://api.example.com', keys: 'k1 · k2 · k3', keysW: 2, load: '2 AKTIF', status: 'SEHAT · 3/3 KEY', aliases: '4 alias' },
    { name: 'azure-eu', url: 'https://res.openai.azure.com', keys: 'ka · kb', keysW: 1, load: '0 AKTIF', status: 'SIAGA · 2/2 KEY', aliases: '2 alias' },
    { name: 'bd-us', url: 'https://bedrock-runtime.us-east-1…', keys: 'ak:sk · ak2:sk2', keysW: 1, load: '1 AKTIF', status: 'SEBAGIAN COOLDOWN · 1/2', aliases: '1 alias' },
  ];
  for (const p of providers) {
    await b.text(p.name, 62, y + 3, { size: 15, weight: 600, ls: '2%' });
    await b.text(p.url, 300, y + 5, { size: 12 });
    await b.text(p.keys, 660, y + 5, { size: 12, fill: INK_DIM });
    await b.text(p.load, 840, y + 5, { size: 12 });
    await b.text(p.status, 1030, y + 5, { size: 12 });
    await b.rect(1232, y - 2, 150, 36, { stroke: HAIR });
    await b.text(p.aliases.toUpperCase() + ' · SEGERA', 1246, y + 9, { size: 11, ls: '18%', weight: 600 });
    await b.rect(48, y + 36, 1344, 1, { fill: HAIR_FAINT });
    y += 52;
  }

  // ---- chain diagram (text, no diagram primitive needed) ----
  y += 18;
  await b.rect(48, y, 1344, 92, { stroke: HAIR });
  await b.text('RANTAI OVERRIDE', 62, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.text('GLOBAL → PROVIDER → MODEL → ALIAS → DEPLOYMENT', 62, y + 44, { size: 16, weight: 600, ls: '6%' });
  await b.text('Field yang disetel langsung pada deployment selalu menang. Konfigurasi lama (aliases/deployments tanpa profil) berperilaku identik.', 62, y + 70, { size: 11, fill: INK_FAINT });
  y += 130;

  // ---- Model profiles + alias overrides ----
  await b.text('MODEL & ALIAS', 48, y, { size: 15, weight: 600, ls: '24%' });
  await b.text('DEFAULT DI PROFIL MODEL · OVERRIDE HANYA PADA ALIAS', 880, y + 4, { size: 11, ls: '16%', fill: INK_FAINT });
  y += 40;
  const acols = [['ALIAS', 62], ['PROFIL MODEL', 340], ['UPSTREAM', 560], ['CONTEXT WINDOW', 900], ['OVERRIDE ALIAS', 1120]];
  for (const [t, x] of acols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, y + 22, 1344, 1, { fill: HAIR });
  y += 34;
  const aliases = [
    { a: 'fast', prof: 'gpt-x', up: 'gpt-x-big', ctx: '128.000 (alias)', ov: 'CONTEXT 128K' },
    { a: 'standard', prof: 'gpt-x', up: 'gpt-x-big', ctx: '200.000 (model)', ov: '—' },
    { a: 'deepseek-uncen', prof: 'ds-v4', up: 'deepseek-ai/…-0731', ctx: '64.000 (model)', ov: 'INJEKSI ON' },
    { a: 'guarded', prof: 'gpt-x', up: 'gpt-x-big', ctx: '400 (alias, compact)', ov: 'ALLOWLIST · NO-TOOLS · NO-STREAM' },
    { a: 'legacy-on', prof: '— (tabel lama)', up: 'model-x', ctx: '—', ov: 'INJEKSI (tabel)' },
  ];
  for (const r of aliases) {
    await b.text(r.a, 62, y + 3, { size: 15, weight: 600, ls: '2%' });
    await b.text(r.prof, 340, y + 5, { size: 12 });
    await b.text(r.up, 560, y + 5, { size: 12, fill: INK_DIM });
    await b.text(r.ctx, 900, y + 5, { size: 12 });
    await b.text(r.ov, 1120, y + 5, { size: 11, ls: '10%', fill: INK_DIM });
    await b.rect(48, y + 36, 1344, 1, { fill: HAIR_FAINT });
    y += 52;
  }

  // ---- key selection panel ----
  y += 18;
  await b.rect(48, y, 1344, 196, { stroke: HAIR });
  await b.text('PEMILIHAN KEY DALAM SATU DEPLOYMENT (7A)', 62, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const sr = await b.text('HEALTH FIRST', 1210, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, y + 40, 1344, 1, { fill: HAIR_FAINT });
  const rows = [
    ['1 · Hanya key sehat', 'tidak cooldown/retire, slot concurrency tersedia'],
    ['2 · Paling sedikit in-flight', 'key sibuk dilewati demi key idle di pool yang sama'],
    ['3 · Seri → bobot key', 'beban nol-seragam berperilaku persis weighted-random lama'],
    ['Pool profil dibagi', 'cooldown 429 dari satu alias terlihat oleh alias lain pada profil yang sama'],
  ];
  let sy = y + 58;
  for (const [k, v] of rows) {
    await b.text(k, 62, sy, { size: 12, ls: '8%', fill: INK_DIM });
    await b.text(v, 460, sy, { size: 12 });
    sy += 28;
  }
  await b.text('Sisa kuota dari header upstream tidak dibaca — upstream tidak konsisten mengirimnya (dinyatakan).', 62, y + 166, { size: 11, fill: INK_FAINT });
  if (sr) await b.rightAlign(sr, 1378);

  await footer(b, 'MOCKUP · PROFIL PROVIDER/MODEL/ALIAS (TAHAP 7A). SEMUA ANGKA DATA DEMO; BACKEND MENGIKUTI CONFIG TOML.');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-profiles.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
