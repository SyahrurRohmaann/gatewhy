import { makeClient, joinLive, builder, shell, footer, makePageAndFrame, VOID, LUMIN, INK_DIM, INK_FAINT, HAIR, HAIR_DIM, HAIR_FAINT } from './build-lib.mjs';

const client = makeClient(51500);
const { run, sleep, tool } = client;

(async () => {
  await joinLive(client);
  const { pageId, frameId } = await makePageAndFrame(client, 'Gatewhy — Deployments', 'Gatewhy — Deployments (1440)');
  const b = builder(client, frameId);
  await shell(b, 'MODEL', { aggregate: true });

  await b.text('Deployments', 48, 148, { size: 56, weight: 600 });
  await b.text('Satu alias, banyak jalan keluar. Tiap deployment membawa provider, base URL, dan bobotnya sendiri; fallback chain menentukan urutan saat deployment sehat habis.', 48, 228, { size: 13, fill: INK_DIM, w: 720 });
  await b.text('TAHAP 3 · PARAMETRIK, BUKAN CABANG DI POOL LAMA', 48, 292, { size: 11, ls: '18%', fill: INK_FAINT });

  // Alias groups
  const groups = [
    {
      alias: 'DeepSeek-Uncen', inject: true, req: '6.204', deps: [
        { name: 'dahl-global', up: 'deepseek-ai/DeepSeek-V4-Flash-0731', w: 70, role: 'UTAMA', status: 'SEHAT (2/3 KEY)', healthy: true },
        { name: 'openrouter', up: 'deepseek/deepseek-chat', w: 30, role: 'CADANGAN', status: 'SEHAT (2/2 KEY)', healthy: true },
        { name: 'together-ai', up: 'deepseek-ai/DeepSeek-V3', w: 0, role: 'FALLBACK · TERAKHIR', status: 'RETIRE (0/2 KEY)', healthy: false },
      ],
    },
    {
      alias: 'GLM-Uncen', inject: true, req: '3.917', deps: [
        { name: 'dahl-global', up: 'zai-org/GLM-5.3-Flash', w: 100, role: 'UTAMA', status: 'SEBAGIAN COOLDOWN (2/3 KEY)', healthy: true },
      ],
    },
    {
      alias: 'MiniMax-M2.7', inject: true, req: '2.359', deps: [
        { name: 'dahl-global', up: 'MiniMaxAI/MiniMax-M2.7', w: 60, role: 'UTAMA', status: 'SEHAT (2/3 KEY)', healthy: true },
        { name: 'azure-openai', up: 'MiniMax-M2.7 (deployment)', w: 40, role: 'CADANGAN', status: 'SEHAT (3/3 KEY)', healthy: true },
      ],
    },
  ];

  let y = 330;
  for (let gi = 0; gi < groups.length; gi++) {
    const g = groups[gi];
    // group header
    await b.text(g.alias, 48, y, { size: 22, weight: 600 });
    if (g.inject) {
      await b.rect(48 + 16 + g.alias.length * 14, y - 2, 74, 24, { stroke: HAIR_DIM });
      await b.text('INJEKSI', 48 + 16 + g.alias.length * 14 + 8, y + 3, { size: 11, ls: '18%' });
    }
    await b.text(g.req + ' REQ 24 JAM · ' + g.deps.length + ' DEPLOYMENT', 880, y + 4, { size: 11, ls: '16%', fill: INK_FAINT });
    y += 36;
    // dep header row
    const cols = [['DEPLOYMENT', 62], ['MODEL UPSTREAM', 340], ['BOBOT', 700], ['PERAN', 760], ['STATUS', 880], ['AKSI', 1232]];
    for (const [t, x] of cols) await b.text(t, x, y, { size: 11, ls: '24%', fill: INK_FAINT });
    await b.rect(48, y + 22, 1344, 1, { fill: HAIR_FAINT });
    y += 34;
    for (const d of g.deps) {
      const fg = d.healthy ? LUMIN : INK_FAINT;
      await b.text(d.name, 62, y + 3, { size: 15, weight: 600, ls: '2%', fill: fg });
      await b.text(d.up, 340, y + 5, { size: 12, fill: d.healthy ? LUMIN : INK_FAINT });
      // weight bar: 120px track, fill by %
      await b.rect(700, y + 6, 44, 10, { stroke: d.healthy ? HAIR_DIM : HAIR_FAINT, fill: 'none' });
      if (d.w > 0) await b.rect(700, y + 6, Math.round(44 * d.w / 100), 10, { fill: d.healthy ? LUMIN : HAIR_FAINT });
      await b.text(d.w + '%', 700, y + 22, { size: 11, ls: '10%', fill: INK_FAINT });
      await b.text(d.role, 760, y + 5, { size: 11, ls: '14%', weight: 600, fill: fg });
      await b.text(d.status, 880, y + 5, { size: 12, fill: fg });
      await b.rect(1232, y - 2, 150, 36, { stroke: HAIR });
      await b.text('UBAH · SEGERA', 1246, y + 9, { size: 11, ls: '18%', weight: 600 });
      await b.rect(48, y + 36, 1344, 1, { fill: HAIR_FAINT });
      y += 52;
    }
    // fallback chain line
    const chain = g.deps.map(d => d.name + ' (' + d.w + '%)').join('  →  ');
    await b.text('CHAIN:  ' + chain, 62, y + 2, { size: 11, ls: '10%', fill: INK_DIM });
    y -= 14;
    if (gi < groups.length - 1) {
      await b.rect(48, y - 6, 1344, 1, { fill: HAIR_FAINT });
      y += 36;
    } else {
      y += 28;
    }
  }

  // Strategy panel
  await b.rect(48, y, 1344, 196, { stroke: HAIR });
  await b.text('STRATEGI SELEKSI (TAHAP 3)', 62, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  const sr = await b.text('HEALTH-AWARE', 1210, y + 14, { size: 11, ls: '24%', fill: INK_DIM });
  await b.rect(48, y + 40, 1344, 1, { fill: HAIR_FAINT });
  const strat = [
    ['Weighted (per deployment)', 'seperti bobot key hari ini, digeneralisasi ke deployment'],
    ['Round-robin / least-busy / lowest-latency', 'pilihan strategi per model group, bukan cabang baru di seleksi lama'],
    ['Priority + fallback chain', 'deployment sehat habis → lanjut ke cadangan, terakhir fallback'],
    ['Circuit breaker per deployment', 'deployment gagal beruntun dibuka sementara, setengah-terbuka untuk probe'],
  ];
  let sy = y + 58;
  for (const [k, v] of strat) {
    await b.text(k, 62, sy, { size: 12, ls: '8%', fill: INK_DIM });
    await b.text(v, 460, sy, { size: 12 });
    sy += 28;
  }
  await b.text('Hari ini seleksi hanya antar-key di satu pool (weighted-random). Halaman ini pola tahap 3; backend deployment belum ada.', 62, y + 166, { size: 11, fill: INK_FAINT });
  if (sr) await b.rightAlign(sr, 1378);

  await footer(b, 'MOCKUP SKALA BESAR · SEMUA ANGKA DATA DEMO. BACKEND SAAT INI SATU UPSTREAM (TAHAP 3 MEMBUKA DEPLOYMENT).');
  await b.finish();

  const frameTxt = await tool('get_node', { id: frameId, depth: 1 });
  try { const j = JSON.parse(frameTxt); console.log('FRAME CHILDREN:', (j.children || []).length, 'h=', j.height); } catch { console.log('FRAME PARSEFAIL'); }
  const OUT = 'D:\\Project Web\\gatewhy\\.impeccable\\review\\figcraft-deployments.png';
  console.log('EXPORT:', (await run('file.export', { ids: [frameId], format: 'png', scale: 1, path: OUT })).slice(0, 300));
  await sleep(1000);
  try { const fs = await import('fs'); console.log('PNG_BYTES:', fs.statSync(OUT).size); } catch (e) { console.log('PNG_MISSING', e.message); }
  console.log('PAGE_ID:', pageId, 'FRAME_ID:', frameId);
  client.kill(); process.exit(0);
})().catch(e => { console.error('FAILED', e.message); try { client.kill(); } catch {} process.exit(1); });
setTimeout(() => { console.log('TIMEOUT'); try { client.kill(); } catch {} process.exit(2); }, 300000);
