import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(48500);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Provider Detail', 'Gatewhy — Provider Detail (1440)');
  const b = builder(client, frameId);
  await shell(b, 'POOL', { aggregate: true });

  // Breadcrumb + heading
  await b.text('POOL / PROVIDERS / DAHL-GLOBAL', 48, 132, { size: 11, ls: '20%', fill: INK_FAINT });
  await b.text('dahl-global', 48, 156, { size: 56, weight: 600 });
  await b.text('inference.dahl.global', 48, 232, { size: 13, fill: INK_DIM });
  await b.text('3 KEY · 5 MODEL · 14.882 REQ 24 JAM · 2/3 KEY SEHAT', 48, 258, { size: 11, ls: '16%', fill: INK_FAINT });
  await b.button(880, 156, 150, 'UBAH · SEGERA', {});
  await b.button(1046, 156, 150, 'NONAKTIFKAN · SEGERA', {});

  // Keys inside pool
  let y = 306;
  await b.text('KEY DI POOL INI', 48, y, { size: 15, weight: 600, ls: '30%' });
  await b.text('SELEKSI WEIGHTED-RANDOM ANTAR KEY DI POOL YANG SAMA', 560, y + 6, { size: 11, ls: '18%', fill: INK_FAINT });
  await b.rect(48, y + 28, 1344, 1, { fill: HAIR });
  y += 44;
  const keyCols = [['NAMA KEY', 62], ['MASK', 300], ['BOBOT', 540], ['STATUS', 640], ['JENDELA', 880], ['REQ 24 JAM', 1035], ['AKSI', 1232]];
  for (const [t, x] of keyCols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, y + 24, 1344, 1, { fill: HAIR_FAINT });
  y += 38;
  const keys = [
    { name: 'dahl-primary', mask: 'sk-…a1b8 · HASH 9F2C…77', w: '1', status: 'AKTIF', why: 'tanpa insiden 24 jam', win: 130, winText: 'SIAGA PENUH', req: '9.204', btn: 'PERIKSA · SEGERA', dashed: false, inverted: false },
    { name: 'dahl-backup', mask: 'sk-…e44d · HASH 41AB…02', w: '2', status: 'COOLDOWN [BARU 09:41]', why: '42 dtk tersisa', win: 91, winText: '42 / 60 DTK', req: '4.118', btn: 'PERIKSA · SEGERA', dashed: true, inverted: false },
    { name: 'dahl-legacy', mask: 'sk-…9f2c · HASH B7E0…19', w: '1', status: 'RETIRE', why: '401 upstream · kembali 18:24 lagi', win: 80, winText: '18:24 / 30:00 MNT', req: '1.560', btn: 'PERIKSA KEY', dashed: false, inverted: true },
  ];
  for (const k of keys) {
    const fg = k.inverted ? VOID : LUMIN;
    const dim = k.inverted ? '#4D4D4D' : INK_FAINT;
    if (k.inverted) await b.rect(48, y - 6, 1344, 52, { fill: LUMIN });
    await b.text(k.name, 62, y + 2, { size: 15, weight: 600, ls: '2%', fill: fg });
    await b.text(k.mask, 300, y + 4, { size: 11, ls: '12%', fill: dim });
    await b.text(k.w, 540, y + 4, { size: 14, fill: fg });
    await b.text(k.status, 640, y + 2, { size: 12, weight: 600, ls: '12%', fill: fg });
    await b.text(k.why, 640, y + 22, { size: 11, ls: '2%', fill: dim, w: 220 });
    await b.rect(880, y + 4, 130, 10, { stroke: k.inverted ? VOID : HAIR_DIM, fill: 'none', ...(k.dashed ? { dashes: [6, 4] } : {}) });
    if (k.win > 0) await b.rect(880, y + 4, k.win, 10, { fill: fg });
    await b.text(k.winText, 880, y + 22, { size: 11, ls: '16%', fill: dim });
    await b.text(k.req, 1035, y + 4, { size: 14, weight: 600, fill: fg });
    await b.rect(1232, y - 2, 150, 36, { stroke: k.inverted ? VOID : HAIR, fill: k.inverted ? LUMIN : VOID });
    await b.text(k.btn, 1246, y + 9, { size: 11, ls: '18%', weight: 600, fill: fg });
    await b.rect(48, y + 36, 1344, 1, { fill: k.inverted ? VOID : HAIR_FAINT });
    y += 52;
  }

  // Models inside pool
  y += 28;
  await b.text('MODEL DI POOL INI', 48, y, { size: 15, weight: 600, ls: '30%' });
  await b.text('ALIAS KLIEN → MODEL UPSTREAM · INJEKSI PER ALIAS', 560, y + 6, { size: 11, ls: '18%', fill: INK_FAINT });
  await b.rect(48, y + 28, 1344, 1, { fill: HAIR });
  y += 44;
  const mCols = [['ALIAS KLIEN', 62], ['MODEL UPSTREAM', 340], ['INJEKSI', 700], ['REQ 24 JAM', 880], ['KEY AKTIF', 1035], ['AKSI', 1232]];
  for (const [t, x] of mCols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
  await b.rect(48, y + 24, 1344, 1, { fill: HAIR_FAINT });
  y += 38;
  const models = [
    { alias: 'DeepSeek-Uncen', up: 'deepseek-ai/DeepSeek-V4-Flash-0731', inject: true, req: '6.204', keyActive: '2/3' },
    { alias: 'GLM-Uncen', up: 'zai-org/GLM-5.3-Flash', inject: true, req: '3.917', keyActive: '2/3' },
    { alias: 'MiniMax-M2.7', up: 'MiniMaxAI/MiniMax-M2.7', inject: true, req: '2.359', keyActive: '2/3' },
    { alias: 'GLM.5.3-Flash', up: 'zai-org/GLM-5.3-Flash', inject: false, req: '1.102', keyActive: '2/3' },
    { alias: 'Qwen3-Lokal', up: 'local/Qwen3-32B', inject: false, req: '0', keyActive: '0/1 (belum)' },
  ];
  for (const m of models) {
    await b.text(m.alias, 62, y + 4, { size: 15, weight: 600, ls: '2%' });
    await b.text(m.up, 340, y + 6, { size: 12 });
    if (m.inject) {
      await b.rect(700, y, 74, 24, { stroke: HAIR_DIM });
      await b.text('INJEKSI', 708, y + 5, { size: 11, ls: '18%' });
    } else {
      await b.text('—', 716, y + 4, { size: 12, fill: INK_FAINT });
    }
    await b.text(m.req, 880, y + 4, { size: 14, weight: 600 });
    await b.text(m.keyActive, 1035, y + 6, { size: 12, fill: INK_DIM });
    await b.rect(1232, y - 2, 150, 36, { stroke: HAIR });
    await b.text('UBAH · SEGERA', 1246, y + 9, { size: 11, ls: '18%', weight: 600 });
    await b.rect(48, y + 36, 1344, 1, { fill: HAIR_FAINT });
    y += 52;
  }

  // Deployment preview panel
  const dy = y + 24;
  await b.rect(48, dy, 1344, 150, { stroke: HAIR });
  await b.text('DEPLOYMENT (TAHAP 3)', 62, dy + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const dr = await b.text('KONSEP MENDATANG', 1180, dy + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, dy + 40, 1344, 1, { fill: HAIR_FAINT });
  await b.text('Hari ini satu alias = satu upstream bersama. Tahap 3 memperkenalkan Deployment: satu alias dapat banyak deployment (base_url + provider + bobot per deployment) dengan fallback chain. Halaman Deployments menunjukkan pola itu.', 62, dy + 58, { size: 12, fill: INK_DIM, w: 1270 });
  await b.text('Sekarang: [models] alias → upstream tunggal. Nanti: alias → [dahl-global (70%), openrouter (30%)] dengan fallback bila deployment sehat habis.', 62, dy + 96, { size: 12 });
  if (dr) await b.rightAlign(dr, 1378);

  await footer(b, 'MOCKUP SKALA BESAR · SEMUA ANGKA DATA DEMO. BACKEND SAAT INI SATU UPSTREAM (TAHAP 3 MEMBUKA DEPLOYMENT).');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-provider-detail.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
