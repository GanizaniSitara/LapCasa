import test from 'node:test';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import { ref, reactive, watch } from 'vue';
import ts from 'typescript';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';

const source = fs.readFileSync(new URL('../src/App.vue', import.meta.url), 'utf8');
const { descriptor } = parse(source);

test('library-wide counters wait until the saved-folder screen is presented, then still refresh', async () => {
  const cases = [
    ['Person.vue','checkFaceStats','getFaceStats',{unprocessed:42},'incompleteCount',42],
    ['AlbumList.vue','refreshAlbumVisibleCounts','getAlbumVisibleCounts',{'1':77},null,null],
    ['AiProgressCorner.vue','poll','getAiProgress',{enabled:true,objects_pending:42},'progress',null],
  ];
  for (const [file,name,api,value,target,expected] of cases) {
    const source = fs.readFileSync(new URL(`../src/components/${file}`,import.meta.url),'utf8');
    const start = source.indexOf(`async function ${name}(`);
    const end = source.indexOf('\n}',start)+2;
    let calls=0;
    const context=vm.createContext({uiStore:{startupPresented:false}, incompleteCount:ref(0),progress:ref(null),
      libConfig:{_libraryId:'one',album:{counts:{}}},albumCountRequest:0,
      [api]:async()=>{calls++;return value;}});
    vm.runInContext(ts.transpile(source.slice(start,end))+`\nglobalThis.run=${name};`,context);
    await context.run(); assert.equal(calls,0,file);
    context.uiStore.startupPresented=true;
    await context.run(); assert.equal(calls,1,file);
    if(file==='AlbumList.vue')assert.equal(context.libConfig.album.counts['1'],77);
    else if(target==='progress')assert.equal(context.progress.value.objects_pending,42);
    else assert.equal(context[target].value,expected);
  }
});

test('hidden initial People ranges cannot start work ahead of the saved folder viewport', () => {
  const content = fs.readFileSync(new URL('../src/components/Content.vue', import.meta.url), 'utf8');
  const start = content.indexOf('function handleVisibleRangeUpdate(');
  const end = content.indexOf('\n// get file list',start);
  const calls = [];
  const context = vm.createContext({uiStore:{startupContentReady:false}, isFoldersAllQuery:()=>true,
    startupVisibleRange:null, lastVisibleRange:{start:91395,end:91430},
    syncHistogramLens:index=>calls.push(['histogram',index]),
    fetchMissingVisibleThumbnails:(start,end)=>calls.push(['thumbnails',start,end])});
  vm.runInContext(ts.transpile(content.slice(start,end)) + '\nglobalThis.update=handleVisibleRangeUpdate;',context);
  context.update({startIndex:0,endIndex:50});
  context.update({startIndex:91395,endIndex:91430});
  assert.deepEqual(calls,[]);
  assert.equal(context.startupVisibleRange.startIndex,91395);
  context.uiStore.startupContentReady=true;
  context.update({startIndex:91395,endIndex:91430});
  assert.deepEqual(calls,[['histogram',91395],['thumbnails',91395,91430]]);
});

test('clicking an unloaded native row hydrates a null virtual slot before selecting it', async () => {
  const content = fs.readFileSync(new URL('../src/components/Content.vue', import.meta.url), 'utf8');
  const start = content.indexOf('async function loadGroupedFileAtIndex(');
  const end = content.indexOf('\nfunction ensureGroupedFileAtIndex', start);
  const rows = { value: [null, null] };
  const context = vm.createContext({
    ensureGroupedFileAtIndex: () => !!rows.value[1]?.file,
    groupedTimelineGroups: {value:[{rowIndex:0,count:1}]}, groupedRows: rows,
    currentContentRequestId: 1, isPendingFileItem: row => !row || row.isPlaceholder,
    getCurrentGroupedQueryRows: async (offset, limit) => {
      assert.deepEqual([offset,limit],[1,1]); return {rows:[{type:'item',file:{id:52}}]};
    },
    normalizeGroupedRowsResult: result => result,
    applyGroupedRows: (loaded, offset) => rows.value.splice(offset, loaded.length, ...loaded),
  });
  vm.runInContext(ts.transpile(content.slice(start,end)) + '\nglobalThis.load=loadGroupedFileAtIndex;',context);
  assert.equal(await context.load(0),true);
  assert.equal(rows.value[1].file.id,52);
});

test('initial row request targets the saved archive location rather than the first People section', () => {
  const content = fs.readFileSync(new URL('../src/components/Content.vue', import.meta.url), 'utf8');
  const start = content.indexOf('function startupFolderRowOffset(');
  const end = content.indexOf('\nasync function initializeGroupedFileList', start);
  const offset = new Function(ts.transpile(content.slice(start, end)) + '\nreturn startupFolderRowOffset;')();
  const groups = [{groupId:'42',rowIndex:0,count:100},
    {groupId:'C:/First',rowIndex:101,count:20}, {groupId:'C:/Archive',rowIndex:122,count:10000}];
  assert.equal(offset(groups, {folderPath:'C:/Archive',itemIndex:4744}, 'C:/First'), 4859);
  assert.equal(offset(groups, null, 'C:/Archive'), 122);
  assert.equal(offset(groups, null, 'C:/Missing'), 101, 'missing saved folder falls back to Folders, never People');
  assert.equal(offset(groups.slice(0,1), null, 'C:/Missing'), null);
  assert.match(content, /getCurrentGroupedQueryRows\(0, openingFolders \? 0 : initialLimit\)/);
});
test('fresh preferences select Folders and secondary hydration preserves saved navigation', () => {
  const configSource = fs.readFileSync(new URL('../src/stores/configStore.js', import.meta.url), 'utf8');
  const constants = fs.readFileSync(new URL('../src/common/constants.ts', import.meta.url), 'utf8');
  const SIDEBAR = vm.runInNewContext(`(${constants.match(/export const SIDEBAR = ([\s\S]*?) as const/)[1]})`);
  const context = vm.createContext({ defineStore: (_, options) => options,
    SIDEBAR, MAP_MARKER_SIZES: [48, 64, 88, 120] });
  vm.runInContext(configSource.replace(/^import .*$/gm, '').replace('export const useConfigStore', 'globalThis.options'), context);
  const options = context.options;
  assert.equal(options.state().main.sidebarIndex, SIDEBAR.ALBUM);
  for (const saved of [0, 1, 2, 3, 6]) {
    const store = { main: { sidebarIndex: saved }, leftPanel: { width: 280 } };
    options.persist.afterHydrate({ store });
    assert.equal(store.main.sidebarIndex, saved);
    assert.equal(store.leftPanel.width, 280, 'saved panel width is preserved');
  }
});
function app({ init = async () => {}, label = 'main', statusFails = false, contentReady = true } = {}) {
  const events = [];
  const config = { main: { sidebarIndex: 6 }, settings: { scale: 1, appearance: 0, lightTheme: 'light', darkTheme: 'dark' } };
  const library = { activePane: 'collection', library: { item: 'on-this-day' },
    index: { status: 0 }, save: async () => events.push('save'),
    init: async () => { events.push('init'); await init(library, config); library._initialized = true; } };
  library.$state = { index: library.index, library: library.library };
  const ui = reactive({ startupContentReady: contentReady, startupPresented:true });
  const restoreFlags = [];
  const stages = [];
  const readyAtRestore = [];
  let mount, closeHandler;
  const win = { label, onCloseRequested: async callback => { closeHandler = callback; return () => {}; },
    close: async () => events.push('close'),
    show: async () => events.push('show'), unminimize: async () => events.push('unminimize') };
  const context = vm.createContext({
    ref, watch, onMounted: callback => { mount = callback; }, onUnmounted() {},
    getCurrentWebviewWindow: () => win, useLibraryStore: () => library,
    useConfigStore: () => config, SIDEBAR: { ALBUM: 1 }, LIB_ITEM: { ALL: 'all-files' },
    useUIStore: () => ui,
    clearIndexRecoveryInfo: async () => events.push('clear-recovery'),
    setTheme() {}, isMac:false, SCALE_VALUES:[1],
    getAppConfig: async () => ({process_library_in_background:false}),
    invoke: async (name,args) => {events.push(name);if(name==='startup_library_loading')stages.push(args?.stage||'opening');if(statusFails)throw Error('status unavailable');},
    nextTick: async () => events.push('nextTick'),
    restoreStateCurrent: async flags => {readyAtRestore.push(context.ready.value);restoreFlags.push(flags);events.push('restore');},
    StateFlags:{ALL:63,VISIBLE:8,MAXIMIZED:4,FULLSCREEN:32},
    requestAnimationFrame: callback => {events.push('paint');queueMicrotask(callback);},
    document:{documentElement:{style:{}}}, window:{addEventListener(){},removeEventListener(){}},
    console:{error(){}}, queueMicrotask,
  });
  vm.runInContext(descriptor.scriptSetup.content.replace(/^import .*$/gm,'').replaceAll('import.meta.env.PROD','true') + '\nglobalThis.ready = isReady;', context);
  return {mount,events,stages,ready:context.ready,config,library,ui,restoreFlags,readyAtRestore,requestClose:event=>closeHandler(event)};
}

test('normal close flushes the Folders position before saving state and closing the window', async () => {
  const a = app();
  await a.mount(); a.events.length = 0;
  let finish;
  a.ui.flushFolderPosition = () => { a.events.push('flush'); return new Promise(resolve => { finish = resolve; }); };
  const closing = a.requestClose({ preventDefault: () => a.events.push('prevent') });
  await new Promise(setImmediate);
  assert.deepEqual(a.events, ['prevent', 'clear-recovery', 'flush']);
  finish(); await closing;
  assert.deepEqual(a.events, ['prevent', 'clear-recovery', 'flush', 'save', 'close']);
});

test('main startup selects Folders after asynchronous backend state restoration', async () => {
  for (const saved of [0, 1, 2, 3, 6]) {
    const a = app({ init: async (library, config) => {
      await Promise.resolve();
      config.main.sidebarIndex = saved;
      library.activePane = 'collection';
      library.library.item = 'on-this-day';
    } });
    await a.mount();
    assert.equal(a.config.main.sidebarIndex, 1);
    assert.equal(a.library.activePane, 'main');
    assert.equal(a.library.library.item, 'all-files');
  }
});

test('startup remains present during pending library initialization, then hands off after main paint', async () => {
  let complete;
  const pending = new Promise(resolve => {complete=resolve;});
  const a=app({init:()=>pending});
  const started=a.mount();
  await new Promise(setImmediate);
  assert.deepEqual(a.events,['startup_library_loading','init']);
  assert.equal(a.ready.value,false);
  complete();
  await started;
  assert.deepEqual(a.events,['startup_library_loading','init','restore','startup_library_loading','nextTick','nextTick','startup_library_loading','restore','show','unminimize','paint','paint','startup_finished']);
  assert.deepEqual(a.stages,['opening','preparing','presenting']);
  assert.equal(a.ready.value,true);
});

test('main window and splash handoff wait for the positioned initial content, not settings alone', async () => {
  const a = app({ contentReady: false });
  const started = a.mount();
  await new Promise(setImmediate);
  assert.equal(a.ready.value, true, 'mount the content at its saved geometry while the window is hidden');
  assert.ok(a.events.includes('restore'), 'measure content at the saved window size');
  assert.ok(!a.events.includes('show'), 'never reveal the transient People view');
  assert.equal(a.ui.startupPresented,false,'nonessential aggregates wait for the actual presented frame');
  assert.ok(!a.events.includes('startup_finished'));
  assert.deepEqual(a.stages,['opening','preparing'],'do not report presenting while destination rows are pending');
  assert.deepEqual(a.restoreFlags, [19], 'initial geometry restore cannot reveal a maximized/fullscreen window');
  a.ui.startupContentReady = true;
  await started;
  assert.ok(a.events.includes('show'));
  assert.deepEqual(a.restoreFlags, [19, 36], 'restore presentation only once Folders is positioned');
  assert.deepEqual(a.readyAtRestore,[false,true],'restore saved geometry before mounting the grid');
  assert.equal(a.ui.startupPresented,true);
  assert.deepEqual(a.stages,['opening','preparing','presenting']);
  assert.equal(a.events.at(-1), 'startup_finished');
});

test('a corrupt library reveals its recovery screen without waiting for an unmounted photo grid', async () => {
  const home = fs.readFileSync(new URL('../src/views/Home.vue', import.meta.url), 'utf8');
  const start = home.indexOf('const checkLibraryEmpty = async () => {');
  const end = home.indexOf('\n};', start) + 3;
  assert.ok(start >= 0 && end > start);
  for (const corrupt of [true, false]) {
    const ui = { startupContentReady: false };
    const check = new Function('databaseCorrupted', 'libraryEmpty', 'invoke', 'config', 'SIDEBAR', 'uiStore',
      ts.transpile(home.slice(start, end)) + '\nreturn checkLibraryEmpty;')(
        ref(null), ref(false), async command => command === 'is_database_corrupted' ? corrupt : [],
        { main: {} }, { ALBUM: 1 }, ui);
    await check();
    assert.equal(ui.startupContentReady, corrupt, 'healthy libraries wait for Content; corrupt ones show recovery');
  }
});

test('library initialization failure still reveals recoverable main UI and dismisses startup', async () => {
  const a=app({init:async()=>{throw Error('library unavailable');}});
  await a.mount();
  assert.equal(a.ready.value,true);
  assert.ok(a.events.includes('show'));
  assert.equal(a.events.at(-1),'startup_finished');
});

test('startup status IPC failure must not skip library initialization or leave the main window hidden', async () => {
  const a=app({statusFails:true});
  await a.mount();
  assert.ok(a.events.includes('init'));
  assert.ok(a.events.includes('show'));
  assert.equal(a.ready.value,true);
});

test('secondary windows do not control the application startup card', async () => {
  const a=app({label:'settings'});
  await a.mount();
  assert.deepEqual(a.events,['init']);
  assert.equal(a.config.main.sidebarIndex, 6);
  assert.equal(a.library.library.item, 'on-this-day');
});

test('startup is a small local page independent of the Vue app and uses the approved size', () => {
  const config=JSON.parse(fs.readFileSync(new URL('../../src-tauri/tauri.conf.json',import.meta.url),'utf8'));
  const splash=config.app.windows.find(w=>w.label==='startup');
  assert.equal(splash.url,'startup.html');
  assert.equal(splash.visible,true);
  assert.deepEqual([splash.width,splash.height],[360,180]);
  assert.equal(config.app.windows.find(w=>w.label==='main').visible,false);
  const page=fs.readFileSync(new URL('../public/startup.html',import.meta.url),'utf8');
  assert.ok(page.length<4000);
  assert.doesNotMatch(page,/<script|https?:\/\//i);
  assert.ok(fs.existsSync(new URL('../public/startup-logo.svg',import.meta.url)));
});

test('startup progress reaches completion with normal and Windows reduced motion settings', () => {
  assert.ok(process.env.LAPCASA_TEST_PYTHON,'Use the provisioned browser environment in tests/README.md');
  const page=fs.readFileSync(new URL('../public/startup.html',import.meta.url),'utf8');
  const script=`async()=>{
    document.documentElement.innerHTML=${JSON.stringify(page)};
    const track=document.getElementById('startup-progress');
    if(track?.getAttribute('role')!=='progressbar')throw Error('Loading progress must be accessible');
    const widths=[];for(const step of [1,2,3,4,5]){
      getComputedStyle(track,'::before').width;
      document.documentElement.style.setProperty('--startup-progress',step*20+'%');
      await new Promise(resolve=>setTimeout(resolve,220));
      const fraction=parseFloat(getComputedStyle(track,'::before').width)/track.getBoundingClientRect().width;
      if(Math.abs(fraction-step/5)>.01)throw Error('Progress did not advance at step '+step+': '+fraction);
      widths.push(fraction);
    }
    return {passed:true,widths};
  }`;
  const require=createRequire(import.meta.url),vue=require.resolve('vue/dist/vue.global.prod.js');
  for(const reducedMotion of ['no-preference','reduce']){
    const run=spawnSync(process.env.LAPCASA_TEST_PYTHON,[fileURLToPath(new URL('./settingsSearch.browser.py',import.meta.url)),vue],
      {env:process.env,input:JSON.stringify({script,reducedMotion}),encoding:'utf8',timeout:60000});
    assert.equal(run.status,0,run.stderr);
    assert.equal(JSON.parse(run.stdout).passed,true);
  }
});

test('App.vue compiles with the startup lifecycle', () => {
  const script=compileScript(descriptor,{id:'App.vue'});
  const template=compileTemplate({source:descriptor.template.content,filename:'App.vue',id:'App.vue',compilerOptions:{bindingMetadata:script.bindings}});
  assert.deepEqual(template.errors,[]);
});

test('platform window-array overrides preserve startup and existing main window controls', () => {
  for (const platform of ['windows','macos']) {
    const config=JSON.parse(fs.readFileSync(new URL(`../../src-tauri/tauri.${platform}.conf.json`,import.meta.url),'utf8'));
    const splash=config.app.windows.find(w=>w.label==='startup');
    assert.ok(splash,`${platform} overrides the base windows array`);
    assert.deepEqual([splash.width,splash.height],[360,180]);
    const main=config.app.windows.find(w=>(w.label||'main')==='main');
    assert.equal(main.minWidth,800);
    assert.equal(main.minHeight,600);
    if(platform==='windows') assert.equal(main.zoomHotkeysEnabled,true);
  }
});
