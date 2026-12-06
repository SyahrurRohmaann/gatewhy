import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(44000);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Providers', 'Gatewhy — Providers (1440)');
  const b = builder(client, frameId);
  await shell(b, 'POOL', { aggregate: true });

  // Heading + search (local filter at scale)
  await b.text('Providers', 48, 148, { size: 56, weight: 600 });
  await b.text('Satu gateway, banyak pool upstream. Tiap provider membawa key dan modelnya sendiri; kesehatan dibaca per pool, bukan per halaman.', 48, 228, { size: 13, fill: INK_DIM, w: 700 });
  await b.inputBox(880, 148, 300, 40, 'Cari provider…');
  await b.button(1196, 148, 196, 'PROVIDER BARU · SEGERA', {});
  await b.text('STATUS STRIP DI ATAS MOCKUP SKALA BESAR · DATA DEMO, BUKAN KONDISI PRODUKSI.', 880, 200, { size: 11, ls: '14%', fill: INK_FAINT, w: 480 });

  // Lede stats
  await b.text('12 PROVIDER · 38 MODEL · 64 KEY · 9/12 POOL SEHAT', 48, 306, { size: 13, weight: 600, ls: '18%' });
  await b.text('2 POOL DALAM PEMULIHAN (COOLDOWN) · 1 RETIRE · 41 ALIAS TERDAFTAR', 48, 330, { size: 11, ls: '16%', fill: INK_FAINT });
  await b.rect(48, 354, 1344, 1, { fill: HAIR });

  // Column headers
  const cols = [['PROVIDER', 62], ['BASE URL', 340], ['KEY', 640], ['MODEL', 700], ['SEHAT', 760], ['REQ 24 JAM', 880], ['STATUS POOL', 1035], ['AKSI', 1232]];
  for (const [t, x] of cols) await b.text(t, x, 368, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, 392, 1344, 1, { fill: HAIR_FAINT });

  // 12 demo providers (varied statuses, one inverted retire row)
  const providers = [
    { name: 'dahl-global',       url: 'inference.dahl.global',  keys: '3 key',  models: '5',  healthy: '2/3', req: '14.882', status: 'SEBAGIAN COOLDOWN', why: '1 key cooldown 42 dtk',        btn: 'DETAIL', dashed: true,  inverted: false },
    { name: 'openai',            url: 'api.openai.com',         keys: '2 key',  models: '8',  healthy: '2/2', req: '9.431',  status: 'SEHAT',            why: 'semua key siap',                 btn: 'DETAIL', dashed: false, inverted: false },
    { name: 'anthropic',         url: 'api.anthropic.com',      keys: '2 key',  models: '4',  healthy: '2/2', req: '7.204',  status: 'SEHAT',            why: 'semua key siap',                 btn: 'DETAIL', dashed: false, inverted: false },
    { name: 'google-ai-studio',  url: 'generativelanguage…',    keys: '4 key',  models: '6',  healthy: '3/4', req: '5.118',  status: 'SEBAGIAN COOLDOWN', why: '1 key cooldown 118 dtk',         btn: 'DETAIL', dashed: true,  inverted: false },
    { name: 'azure-openai',      url: '…openai.azure.com',      keys: '3 key',  models: '5',  healthy: '3/3', req: '4.902',  status: 'SEHAT',            why: 'semua key siap',                 btn: 'DETAIL', dashed: false, inverted: false },
    { name: 'deepinfra',         url: 'api.deepinfra.com',      keys: '2 key',  models: '9',  healthy: '2/2', req: '3.776',  status: 'SEHAT',            why: 'semua key siap',                 btn: 'DETAIL', dashed: false, inverted: false },
    { name: 'together-ai',       url: 'api.together.xyz',       keys: '2 key',  models: '7',  healthy: '1/2', req: '2.540',  status: 'RETIRE',           why: '1 key retire · 401 upstream',    btn: 'DETAIL', dashed: false, inverted: true },
    { name: 'groq',              url: 'api.groq.com',           keys: '1 key',  models: '3',  healthy: '1/1', req: '1.913',  status: 'SEHAT',            why: 'semua key siap',                 btn: 'DETAIL', dashed: false, inverted: false },
    { name: 'mistral',           url: 'api.mistral.ai',         keys: '1 key',  models: '4',  healthy: '1/1', req: '987',    status: 'SEHAT',            why: 'semua key siap',                 btn: 'DETAIL', dashed: false, inverted: false },
    { name: 'openrouter',        url: 'openrouter.ai',          keys: '2 key',  models: '12', healthy: '2/2', req: '1.204',  status: 'BELUM TERDAFTAR',  why: 'baru terdeteksi, belum masuk pool', btn: 'DAFTARKAN · SEGERA', dashed: false, inverted: false, wide: true },
    { name: 'vllm-lokal',        url: 'localhost:8000',         keys: '1 key',  models: '2',  healthy: '—',   req: '0',      status: 'BELUM TERDAFTAR',  why: 'deployment lokal belum masuk pool', btn: 'DAFTARKAN · SEGERA', dashed: false, inverted: false, wide: true },
    { name: 'cloudflare-ai',     url: 'api.cloudflare.com',     keys: '2 key',  models: '6',  healthy: '2/2', req: '763',    status: 'SEHAT',            why: 'semua key siap',                 btn: 'DETAIL', dashed: false, inverted: false },
  ];
  let ry = 408;
  for (const p of providers) {
    const fg = p.inverted ? VOID : LUMIN;
    const dim = p.inverted ? '#4D4D4D' : INK_FAINT;
    if (p.inverted) await b.rect(48, ry - 6, 1344, 52, { fill: LUMIN });
    await b.text(p.name, 62, ry + 2, { size: 15, weight: 600, ls: '2%', fill: fg });
    await b.text(p.url, 340, ry + 4, { size: 12, fill: p.inverted ? VOID : INK_DIM, w: 280 });
    await b.text(p.keys, 640, ry + 4, { size: 12, fill: fg });
    await b.text(p.models, 700, ry + 4, { size: 12, fill: fg });
    await b.text(p.healthy, 760, ry + 4, { size: 12, weight: 600, fill: fg });
    await b.text(p.req, 880, ry + 4, { size: 14, weight: 600, fill: fg });
    await b.text(p.status, 1035, ry + 2, { size: 12, weight: 600, ls: '12%', fill: fg });
    await b.text(p.why, 1035, ry + 22, { size: 11, ls: '2%', fill: dim, w: 180 });
    const btnX = p.wide ? 1228 : 1232, btnW = p.wide ? 164 : 150;
    await b.rect(btnX, ry - 2, btnW, 36, { stroke: p.inverted ? VOID : HAIR, fill: p.inverted ? LUMIN : VOID });
    await b.text(p.btn, btnX + 14, ry + 9, { size: 11, ls: '18%', weight: 600, fill: fg });
    await b.rect(48, ry + 40, 1344, 1, { fill: p.inverted ? VOID : HAIR_FAINT });
    ry += 52;
  }

  // Footnote row
  await b.text('Klik DETAIL membuka halaman provider (key + model di dalam pool). Provider baru masuk lewat Admin API (tahap 4); saat ini hanya lewat config.toml.', 48, ry + 16, { size: 11, fill: INK_FAINT, w: 1100 });

  await footer(b, 'MOCKUP SKALA BESAR · SEMUA ANGKA DATA DEMO. BACKEND SAAT INI SATU UPSTREAM (TAHAP 3 MEMBUKA DEPLOYMENT).');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-providers.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
