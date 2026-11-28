// Execute the production licence/download handlers without opening any app window.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';
import { ref } from 'vue';
import { spawnSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const source=fs.readFileSync(new URL('../src/components/ModelDownloads.vue',import.meta.url),'utf8');
const descriptor=parse(source).descriptor;
const ast=ts.createSourceFile('ModelDownloads.ts',descriptor.scriptSetup.content,ts.ScriptTarget.Latest,true,ts.ScriptKind.TS);
const tool={id:'ffmpeg',label:'FFmpeg media tools',revision:'pinned-terms-and-files',total_bytes:109728040,
  unavailable:'',installed:false,bundled:false};
function handlers(options={}) {
  const calls=[];
  const bindings={props:{prompt:!!options.prompt},disposed:false,requestId:'',
    ...Object.fromEntries(['accepted','cancelling','received','total','notice'].map(k=>[k,ref(false)])),
    ...Object.fromEntries(['busy','phase','loadError','error','success'].map(k=>[k,ref('')])),
    selected:ref({...tool}),tool:ref({...tool}),packs:ref([]),
    dialog:ref({close(){},showModal(){}}),crypto:{randomUUID:()=> 'request-one'},
    getCurrentWebviewWindow:()=>({label:'main'}),
    invoke:async(command,args)=>{
      calls.push({command,args});
      if(command==='model_packs')return [{id:'search',label:'Visual search'}];
      if(command==='media_tool_status')return {...tool,installed:!!options.installed,unavailable:options.unavailable||''};
      if(command==='media_tool_notice')return !!options.needed;
      if(command==='model_download'&&options.failure)throw Error(options.failure);
      if(command==='model_cancel')return true;
    },
  };
  const functions=ast.statements.filter(s=>ts.isFunctionDeclaration(s)).map(s=>s.getText(ast)).join('\n');
  const api=new Function(...Object.keys(bindings),ts.transpile(functions+
    ';return {download,cancel,refresh,refreshNotice,dismissNotice,review,displayLabel};',
    {target:ts.ScriptTarget.ES2022}))(...Object.values(bindings));
  return {api,calls,...bindings};
}

test('media downloader component compiles without changing the model catalogue',()=>{
  const script=compileScript(descriptor,{id:'media'});
  assert.deepEqual(compileTemplate({source:descriptor.template.content,filename:'ModelDownloads.vue',id:'media',
    compilerOptions:{bindingMetadata:script.bindings}}).errors,[]);
  const catalogue=JSON.parse(fs.readFileSync(new URL('../../src-tauri/src/model_catalog.json',import.meta.url),'utf8'));
  assert.deepEqual(catalogue.map(p=>p.id),['search','people','objects','ocr','selection']);
});

test('no network download before explicit current-term acceptance',async()=>{
  const h=handlers();
  await h.api.refresh();
  assert.deepEqual(h.calls.map(c=>c.command),['model_packs','media_tool_status']);
  h.calls.length=0;
  await h.api.download();assert.deepEqual(h.calls,[]);
  h.accepted.value=true;h.selected.value.unavailable='unsupported';
  await h.api.download();assert.deepEqual(h.calls,[]);
  h.selected.value.unavailable='';h.selected.value.installed=true;
  await h.api.download();assert.deepEqual(h.calls,[]);
});

test('accepted media download uses the existing revision-bound cancellable API',async()=>{
  const h=handlers({prompt:true});h.accepted.value=true;h.notice.value=true;
  await h.api.download();
  assert.deepEqual(h.calls.slice(0,2),[
    {command:'media_tool_dismiss',args:undefined},
    {command:'model_download',args:{id:'ffmpeg',requestId:'request-one',accepted:true,revision:tool.revision}},
  ]);
  assert.equal(h.success.value,'FFmpeg media tools are ready.');
  assert.equal(h.notice.value,false);assert.equal(h.busy.value,'');
});

test('failed download clears busy state and preserves retry access',async()=>{
  const h=handlers({prompt:true,failure:'checksum rejected'});h.accepted.value=true;h.notice.value=true;
  await h.api.download();
  assert.match(h.error.value,/checksum rejected/);assert.equal(h.busy.value,'');
  assert.equal(h.notice.value,true);
  assert.equal(h.calls.filter(c=>c.command==='model_download').length,1);
});

test('Not now is remembered without starting a download',async()=>{
  const h=handlers({prompt:true,needed:true});
  await h.api.refreshNotice();assert.equal(h.notice.value,true);
  await h.api.dismissNotice();assert.equal(h.notice.value,false);
  assert.ok(h.calls.some(c=>c.command==='media_tool_dismiss'));
  assert.ok(!h.calls.some(c=>c.command==='model_download'));
});

test('installed or unsupported tools do not show a first-use prompt',async()=>{
  for(const options of [{installed:true},{unavailable:'Windows x64 only'}]) {
    const h=handlers({prompt:true,needed:true,...options});
    await h.api.refreshNotice();assert.equal(h.notice.value,false);
  }
});

test('real licence dialog and first-use notice work in a private headless browser',()=>{
  assert.ok(process.env.LAPCASA_TEST_PYTHON,'Set the provisioned browser test environment (tests/README.md)');
  const compiled=ts.transpile(compileScript(descriptor,{id:'media',inlineTemplate:true}).content,
    {module:ts.ModuleKind.CommonJS,target:ts.ScriptTarget.ES2022});
  const script=`async()=>{
    const calls=[],events={};
    // This fixture uses about:blank; the real Tauri origin is a secure context.
    if(!crypto.randomUUID)crypto.randomUUID=()=> 'fixture-request';
    const pack=${JSON.stringify({...tool,purpose:'Optional media previews',provider:'Synthetic provider',licence:'GPL-3.0-or-later',
      licence_url:'https://example.invalid/terms',licence_text:'Synthetic licence fixture',restriction:'Fixture only'})};
    const invoke=async(command,args)=>{calls.push({command,args});
      if(command==='model_packs')return [];
      if(command==='media_tool_status')return pack;
      if(command==='media_tool_notice')return true;
    };
    const exports={};
    const require=name=>name==='vue'?Vue:name==='@tauri-apps/api/core'?{invoke}:
      name==='@tauri-apps/api/event'?{listen:async(name,fn)=>{events[name]=fn;return ()=>{delete events[name]}}}:
      {getCurrentWebviewWindow:()=>({label:'main'})};
    new Function('require','exports',${JSON.stringify(compiled)})(require,exports);
    const errors=[];const flush=async()=>{for(let i=0;i<12;i++){await Promise.resolve();await Vue.nextTick()}};
    const mount=props=>{const app=Vue.createApp(exports.default,props);app.config.errorHandler=e=>errors.push(String(e));app.mount('#app');return app};
    const check=(value,message)=>{if(!value)throw Error(message)};
    let app=mount({});await flush();
    check(document.querySelector('[data-model-pack="ffmpeg"]'),'Settings has optional tool row');
    document.querySelector('[data-model-pack="ffmpeg"] button').click();await flush();
    check(document.querySelector('dialog').open,'review opens a licence dialog');
    check(document.querySelector('#model-licence-title').textContent.includes('FFmpeg media tools — GPL'),'tool title avoids model wording');
    check(document.querySelector('[data-model-accept]').disabled,'acceptance is required');
    check(!calls.some(c=>c.command==='model_download'),'review alone does not download');
    const terms=document.querySelector('[data-model-terms]');terms.checked=true;terms.dispatchEvent(new Event('change',{bubbles:true}));await flush();
    check(!document.querySelector('[data-model-accept]').disabled,'explicit acceptance enables download');
    document.querySelector('[data-model-accept]').click();await flush();
    check(calls.filter(c=>c.command==='model_download').length===1,'one explicit download: '+JSON.stringify({calls,errors}));
    check(document.querySelector('[role="status"]').textContent==='FFmpeg media tools are ready.','tool success wording');
    app.unmount();calls.length=0;
    app=mount({prompt:true});await flush();
    check(document.querySelector('[aria-label="Optional media tools"]'),'first-use notice visible');
    check(!document.querySelector('dialog').open,'first-use notice is non-modal');
    [...document.querySelectorAll('button')].find(b=>b.textContent==='Review download').click();await flush();
    check(document.querySelector('dialog').open && !document.querySelector(':modal'),'licence review leaves the library interactive');
    check(document.querySelector('[data-model-accept]').disabled,'inline review requires explicit acceptance');
    [...document.querySelectorAll('button')].find(b=>b.textContent==='Decline').click();await flush();
    [...document.querySelectorAll('button')].find(b=>b.textContent==='Not now').click();await flush();
    check(!document.querySelector('[aria-label="Optional media tools"]'),'Not now hides notice');
    check(calls.some(c=>c.command==='media_tool_dismiss'),'dismissal persisted');
    check(!calls.some(c=>c.command==='model_download'),'Not now does not download');
    app.unmount();check(!errors.length,errors.join(';'));return {passed:true,errors};
  }`;
  const vue=createRequire(import.meta.url).resolve('vue/dist/vue.global.prod.js');
  const run=spawnSync(process.env.LAPCASA_TEST_PYTHON,[fileURLToPath(new URL('./settingsSearch.browser.py',import.meta.url)),vue],
    {env:process.env,input:JSON.stringify({script}),encoding:'utf8',timeout:60000});
  assert.equal(run.status,0,run.stderr);
  assert.equal(JSON.parse(run.stdout).passed,true);
});
