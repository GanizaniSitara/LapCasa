// Exercise production editor watchers, recipe restoration, draft inputs and saves.
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import ts from 'typescript';
import { parse, compileScript, compileTemplate } from '@vue/compiler-sfc';
import { ref, computed, watch, nextTick, effectScope } from 'vue';

const source=fs.readFileSync(new URL('../src/views/ImageEditor.vue',import.meta.url),'utf8');
const ast=ts.createSourceFile('ImageEditor.ts',parse(source).descriptor.scriptSetup.content,ts.ScriptTarget.Latest,true,ts.ScriptKind.TS);
const steps={};
new Function('exports',ts.transpile(fs.readFileSync(new URL('../src/common/sliderSteps.ts',import.meta.url),'utf8'),{module:ts.ModuleKind.CommonJS}))(steps);
function declaration(name) {
  const node=ast.statements.find(s=>ts.isFunctionDeclaration(s)?s.name?.text===name:
    ts.isVariableStatement(s)&&s.declarationList.declarations.some(d=>d.name.getText(ast)===name));
  assert.ok(node,`Production editor declaration missing: ${name}`);
  return node.getText(ast);
}
function evaluate(code, bindings) {
  return new Function(...Object.keys(bindings),ts.transpile(code,{target:ts.ScriptTarget.ES2022}))(...Object.values(bindings));
}

test('editor arrows follow the ranked search photos, including late picture matches, and stop at either end', async () => {
  const results = ref([{ id: 7, file_type: 1 }, { id: 20, file_type: 2 }, { id: 3, file_type: 1, isPlaceholder: true }]);
  const props = { searchResults: results.value, initialFile: results.value[0] };
  const fileInfo = ref(props.initialFile);
  const folderReads = [];
  const scope = effectScope();
  try {
    const filmstrip = source.slice(source.indexOf('const searchPhotos ='), source.indexOf('const editorStrip ='));
    const nav = scope.run(() => evaluate(`
      ${filmstrip}
      let photoNavigation = Promise.resolve(), pendingSteps = 0, stripFolder = '';
      ${declaration('loadFolderFilmstrip')}
      ${declaration('crossFolder')}
      ${declaration('navigatePhoto')}
      ${declaration('changeNavigationScope')}
      return { open: loadFolderFilmstrip, move: step => { navigatePhoto(step); return photoNavigation; },
        scope: value => { changeNavigationScope(value); return photoNavigation; } };
    `, {
      props, fileInfo, ref, watch, computed, nextTick, editorUnmounted: false,
      historyError: ref(''), getFolderPath: () => 'folder B', getQueryFileIds: query => { folderReads.push(query.searchFolder); return [3,99]; },
      loadFolderSections: () => { folderReads.push('folders'); return []; },
      centerFilmstripSelection() {}, hydrateFilmstrip() {}, waitForImageReady() {},
      switchPhoto(id) { fileInfo.value = { id }; },
    }));
    await nav.open();
    await nav.move(-1); assert.equal(fileInfo.value.id, 7);
    await nav.move(1); assert.equal(fileInfo.value.id, 3);
    await nav.move(1); assert.equal(fileInfo.value.id, 3);
    results.value.push({ id: 11, file_type: 1 });
    await nextTick();
    await nav.move(1); assert.equal(fileInfo.value.id, 11);
    await nav.move(-1); assert.equal(fileInfo.value.id, 3);
    assert.deepEqual(folderReads, []);
    await nav.scope('album'); assert.equal(fileInfo.value.id, 3);
    await nav.move(1); assert.equal(fileInfo.value.id, 99);
    results.value.push({ id: 15, file_type: 1 }); await nextTick();
    await nav.move(1); assert.equal(fileInfo.value.id, 99);
    await nav.scope('search'); assert.equal(fileInfo.value.id, 3);
    await nav.move(1); assert.equal(fileInfo.value.id, 11);
    await nav.move(1); assert.equal(fileInfo.value.id, 15);
    assert.deepEqual(folderReads, ['folder B']);
  } finally { scope.stop(); }
});

test('Lucky names are visible over the single photo and still describe each comparison pane', () => {
  const span=source.match(/<span v-if="([^"]+)"[^>]*\n\s*:class="([^"]+)"\s*\n\s*data-comparison-filter-pill="selected">/);
  assert.ok(span,'Selected-photo filter label is present');
  const visible=new Function('comparisonMode','activeLuckyStep',`return ${span[1]};`);
  const position=new Function('comparisonMode',`return ${span[2]};`);
  assert.equal(visible('single',0),false,'clearing Lucky removes its single-photo label');
  const labels=evaluate(`${declaration('IAUTO_PRESET_LABELS')};${declaration('filterPillLabel')};return filterPillLabel;`,
    {imageEditState:edits=>edits});
  for(const [step,name] of ['Balanced','Natural','Landscape','Portrait','Vivid'].entries()){
    assert.equal(visible('single',step+1),true);
    assert.equal(labels({auto_enhance:true,auto_enhance_preset:step+1}),`Lucky ${step+1}/5: ${name}`);
  }
  assert.equal(labels({auto_enhance:false,auto_enhance_preset:5}),'Unfiltered','undo/Original must not retain a previous style');
  assert.equal(position('single'),'top-2');
  for(const mode of ['photos','original']){
    assert.equal(visible(mode,0),true);
    assert.equal(position(mode),'top-8','existing comparison captions keep their position');
  }
});

test('Escape leaves either colour picker without changing edits or closing the editor', () => {
  for (const tool of ['Neutral Color Picker', 'Temperature Picker']) {
    const activeTool = ref(tool), edits = { temperature: 12, neutral: [1, 1, 1] };
    const before = structuredClone(edits), events = [];
    const handle = evaluate(`${declaration('cancelActiveTool')};${declaration('handleKeyDown')};return handleKeyDown;`, {
      activeTool, picasaTools: ref(edits), maskMode: ref(false), cropStatus: ref(0), showDiffPreview: ref(false),
      exportDialog: ref(null), uiStore: { isInputActive: () => true },
      editHistoryAction: () => null, handleAutomaskKey: () => false, handleMaskKey: () => false,
      isEditableTarget: () => false, Element: class {},
      clickCancel: () => { throw Error('must stay in editor'); },
    });
    handle({ key: 'Escape', target: {}, preventDefault: () => events.push('prevent'),
      stopPropagation: () => events.push('stop') });
    assert.equal(activeTool.value, '');
    assert.deepEqual(events, ['prevent', 'stop']);
    assert.deepEqual(edits, before);
  }
});

test('colour-picking controls compile with an eyedropper cursor and a Cancel action for both pickers', () => {
  const { descriptor } = parse(source);
  const script = compileScript(descriptor, { id: 'ImageEditor.vue' });
  const template = compileTemplate({ source: descriptor.template.content, filename: 'ImageEditor.vue',
    id: 'ImageEditor.vue', compilerOptions: { bindingMetadata: script.bindings } });
  assert.deepEqual(template.errors, []);
  for (const tool of ['Neutral Color Picker', 'Temperature Picker']) {
    const branch = descriptor.template.content.split(`v-else-if="activeTool==='${tool}'"`)[1].split('</template>')[0];
    assert.match(branch, /data-colour-picker-cancel @click="cancelActiveTool"/);
    assert.match(branch, />Cancel<.*>Esc</s);
  }
  assert.match(source, /data-colour-picker="activeTool === 'Neutral Color Picker' \|\| activeTool === 'Temperature Picker'"/);
  assert.match(descriptor.styles[0].content, /data-colour-picker="true".*\n.*cursor: url\("data:image\/svg\+xml/s);
});

test('photo readiness prepares selection before a click and shares the in-flight load',async()=>{
  const scope=effectScope(),calls=[],pending=[];
  const fileInfo=ref({id:0}),imageReady=ref(false);
  const code=source.slice(source.indexOf('const selectStatus ='),source.indexOf('// A click in Click to select mode'));
  try {
    const api=scope.run(()=>evaluate(`${code};return {prepareSelect,selectPreparing};`,{
      ref,computed,watch,fileInfo,imageReady,activeTool:ref(''),maskMode:ref(false),selectPoints:ref([]),
      cropStatus:ref(0),imageStyle:ref({}),MASK_EFFECTS:[],editorUnmounted:false,
      onMounted:()=>{},onUnmounted:()=>{},listen:()=>Promise.resolve(()=>{}),
      invoke:(command,args)=>{calls.push({command,args});return new Promise(resolve=>pending.push(resolve));},
    }));
    await nextTick();assert.equal(calls.length,0,'no model preparation without an editor photo');
    fileInfo.value={id:101};await nextTick();assert.equal(calls.length,0,'wait for the photo to be ready');
    imageReady.value=true;await nextTick();
    assert.deepEqual(calls,[{command:'select_prepare',args:{fileId:101}}]);
    const firstClick=api.prepareSelect();assert.equal(calls.length,1,'a click shares the proactive preparation');
    pending.shift()();await firstClick;assert.equal(api.selectPreparing.value,false);
    await api.prepareSelect();assert.equal(calls.length,1,'prepared photo is reused');
    imageReady.value=false;fileInfo.value={id:202};await nextTick();assert.equal(calls.length,1);
    imageReady.value=true;await nextTick();assert.equal(calls[1].args.fileId,202);
    pending.shift()();await api.prepareSelect();
  } finally {scope.stop();}
});

test('Auto Contrast and Auto Color survive Fill Light draft and recipe flush',async()=>{
  const scope=effectScope(),calls=[],saves=[];
  const automatic={autoContrast:{low:[5,7,9],gain:[1.1,1.2,1.3]},autoColor:[1.02,0.98,1.01]};
  let server={recipe:{picasa:{fillLight:0}}};
  const fileInfo=ref({id:1,file_path:'/photos/input.jpg',width:80,height:60,edits:JSON.stringify(server)});
  const refs=Object.fromEntries(['imageReady','activeTool','initialImageSrc','imageSrc','imageWidth','imageHeight','isPortrait',
    'containerRect','containerBounds','enableTransition','cropStatus','cropApplied','cropAngle','redEye','rotate',
    'isFlippedX','isFlippedY','brightness','contrast','saturation','hue','blur','selectedFilter','historyError','effectPreviewSrc']
    .map(name=>[name,ref(name==='activeTool'?'':0)]));
  refs.imageReady.value=true;
  const decodedImage = {}, imageRef = ref(decodedImage), heldImage = ref(null), recipePreviewGeneration = ref(0);
  const bindings={ref,computed,watch,nextTick,...steps,...refs,fileInfo,initialDisplayRotate:ref(0),
    imageRef, heldImage, recipePreviewGeneration,
    containerRef:ref({getBoundingClientRect:()=>({left:0,top:0,width:800,height:600})}),containerPadding:0,
    crop:ref({left:0,top:0,width:0,height:0}),resizeOutput:ref({hasResize:false,width:80,height:60}),
    newFileName:ref('input'),config:{settings:{},imageEditor:{quality:0}},
    uiStore:{activeAdjustments:{},clearActiveAdjustments:()=>{}},isPortraitForRotation:()=>false,
    getPreviewUrl:()=>'/preview',getSelectedOutputFormat:()=> 'jpg',getFullPath:(a,b)=>a+'/'+b,
    getFolderPath:()=>'/photos',combineFileName:(a,b)=>a+'.'+b,sendToParent:()=>{},
    onImageLoad:async()=>{refs.imageReady.value=true;},onUnmounted:()=>{},
    requestAnimationFrame:fn=>queueMicrotask(fn),setTimeout:()=>1,clearTimeout:()=>{},
    getFileInfo:async()=>({...fileInfo.value,edits:JSON.stringify(server)}),
    invoke:async(command,args)=>{
      calls.push({command,args});
      if(command==='batch_edit_images'){
        const key=args.op==='auto_contrast'?'autoContrast':'autoColor';
        server.recipe.picasa[key]=automatic[key];return {failed:[]};
      }
      if(command==='render_edit_draft')return '/draft';
      throw Error('Unexpected command '+command);
    },
    saveImageRecipe:async(id,params)=>{saves.push({id,params});server={recipe:params};return JSON.stringify(server);},
  };
  class RangeInput {type='range';}
  bindings.HTMLInputElement=RangeInput;bindings.document={activeElement:new RangeInput()};
  const names=['emptyTools','picasaTools','savedEditState','initEditImageLoadingId','initEditImage','setEditParams',
    'restoringHistory','pendingRecipe','recipeTimer','recipeWrites','persistRecipeStep','flushRecipeSteps',
    'restoreEditorControls','selectPicasaTool','recipeBaseSignature','refreshBasePreview','sliderGesture','sliderMoving'];
  const draft=source.slice(source.indexOf('const TONE_KEYS ='),source.indexOf('// Where the Retouch areas'));
  const recipeWatch=source.slice(source.indexOf('watch([rotate, isFlippedX'),source.indexOf('</script>'));
  try {
    const api=scope.run(()=>evaluate(`let autoPresetRequestId=0,editorUnmounted=false,baseSignature='',heldElement=null;
      ${names.map(declaration).join('\n')};${draft};${recipeWatch};
      return {selectPicasaTool,picasaTools,paintFillDraft:()=>fillDraft.request(),flushRecipeSteps};`,bindings));
    for(const tool of ['Auto Contrast','Auto Color']){
      await api.selectPicasaTool(tool);await nextTick();
      assert.equal(heldImage.value,true);
      assert.equal(recipePreviewGeneration.value,tool==='Auto Contrast'?1:2);
      const expected=tool==='Auto Contrast'?{autoContrast:automatic.autoContrast}:automatic;
      for(const [key,value] of Object.entries(expected))assert.deepEqual(api.picasaTools.value[key],value);
      api.picasaTools.value.fillLight+=20;await nextTick();api.paintFillDraft();
      for(let i=0;i<6;i++)await Promise.resolve();
      const draft=calls.filter(c=>c.command==='render_edit_draft').at(-1).args.picasa;
      for(const [key,value] of Object.entries(expected))assert.deepEqual(draft[key],value,`${key} in draft`);
      await api.flushRecipeSteps();
      const saved=saves.at(-1).params.picasa;
      for(const [key,value] of Object.entries(expected))assert.deepEqual(saved[key],value,`${key} in saved recipe`);
      assert.equal(saved.fillLight,tool==='Auto Contrast'?20:40);
    }
  } finally {scope.stop();}
});
