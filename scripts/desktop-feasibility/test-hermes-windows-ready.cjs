'use strict';
const assert=require('node:assert/strict'),fs=require('node:fs'),vm=require('node:vm');
const {EventEmitter}=require('node:events');
async function trial(scenario) {
 const menuFailure=scenario.startsWith('menu-failure-');
 const deadline=menuFailure||scenario==='frame-request-error'?120000:3000;
 let clock=0,opened=false,owner=true,refreshClicks=0,pillClicks=0,escapes=0,skipClicks=0,rowReads=0;
 let clickCalls=0,snapshotCalls=0,choiceAcquisitions=0,coverProofs=0,choiceEnabledReads=0;
 let coverReads=0, actionSamples=0, frameReads=0, pillSamples=0, coverDismissed=false;
 let onboardingPresent=scenario.startsWith('onboarding-') && !scenario.startsWith('onboarding-late-');
 let pageReplacedByOwner=false,choiceReplaced=false;
 const session=new EventEmitter(); session.send=async method=>{
   if(method!=='Page.getFrameTree')return;
   frameReads++;
   if(scenario==='frame-request-owner-loss'){owner=false;throw new Error('PRIVATE');}
   if(scenario==='frame-request-error'||scenario==='frame-request-recover'&&frameReads<=2)throw new Error('PRIVATE');
   if(scenario==='menu-failure-target-closed'&&clickCalls)throw new Error('PRIVATE');
   if(scenario==='stalled-frame')return new Promise(()=>{});
   const url=new URL(page.url());
   return {frameTree:{frame:{id:scenario==='frame-replaced' && clock>=100?'other':'main',
     loaderId:(scenario==='onboarding-choice-replaced-frame-loss'&&choiceReplaced)||(scenario==='reload' && clock>=100)||(scenario==='frame-transition-reload'&&frameReads>1)?'new':'original',
     url:scenario==='frame-url-mismatch'?'file:///foreign/index.html':url.href.slice(0,url.href.length-url.hash.length),
     urlFragment:scenario.startsWith('frame-transition-')&&frameReads===1?'':scenario==='frame-fragment-mismatch'?'#/foreign':scenario==='frame-fragment-invalid'?null:scenario==='frame-fragment-missing'?undefined:url.hash}}};
 };
 const point={x:5,y:5,left:0,top:0,width:20,height:20};
 const document={};
 const element=(attrs={})=>({isConnected:true,ownerDocument:document,innerText:'',
   getAttribute:key=>attrs[key]??null,getBoundingClientRect:()=>({width:20,height:20})});
 const clicked=element({'aria-label':'Model · PRIVATE: qwen3.6'});
 const currentControl=element({'aria-label':'Model · PRIVATE: qwen3.6'});
 const root=element(),replacementRoot=element();
 root.querySelectorAll=()=>[scenario==='menu-failure-control-loss'?currentControl:clicked];
 const item=element();item.innerText='Refresh models';
 const menuElement=element();menuElement.querySelectorAll=()=>[item];
 document.querySelectorAll=selector=>selector==='[data-slot="composer-root"]'
   ?[scenario==='menu-failure-root-loss'?replacementRoot:root]:opened?[menuElement]:[];
 const editorHandle={},rootHandle={evaluate:async(callback,control)=>{
   snapshotCalls++;assert.equal(control,handle);
   if(scenario==='menu-failure-observer-throw')throw new Error('PRIVATE');
   if(scenario==='menu-failure-delayed-open' && snapshotCalls===2){opened=true;pillClicks++;}
   if(scenario==='menu-failure-settle-owner-loss' && snapshotCalls===2)owner=false;
   if(scenario==='menu-failure-settle-document-loss' && snapshotCalls===2){root.ownerDocument={};clicked.ownerDocument={};}
   if(scenario==='menu-failure-settle-control-loss' && snapshotCalls===2)clicked.isConnected=false;
   if(scenario==='menu-failure-root-loss'){root.isConnected=false;clicked.isConnected=false;}
   if(scenario==='menu-failure-control-loss')clicked.isConnected=false;
   if(scenario==='menu-failure-foreign-document'){root.ownerDocument={};clicked.ownerDocument={};}
   return callback(root,clicked);
 }};
 const handle={dispose:async()=>{},evaluate:async(_callback,diagnostic)=>{
 pillSamples++;
 if(opened && ['catalog-during-preclick','startup-only-catalog'].includes(scenario)) {
   for(const [direction,value] of [['Sent',{jsonrpc:'2.0',id:90,method:'model.options',params:{profile:'default',explicit_only:true}}],
       ['Received',{jsonrpc:'2.0',id:90,result:{providers:[{models:['qwen3.6']}]}}]])
     session.emit('Network.webSocketFrame'+direction,{requestId:'socket',response:{opcode:1,payloadData:JSON.stringify(value)}});
 }

 if ((scenario.startsWith('onboarding-late-') && pillSamples===2)
     || (scenario==='onboarding-auto-dismiss-reappears' && pillSamples===3)
     || (scenario==='onboarding-return-after-skip' && skipClicks===1)) onboardingPresent=true;
 if(scenario==='onboarding-late-owner-loss' && pillSamples===2)owner=false;
 const covered=scenario==='covered'||onboardingPresent||scenario==='onboarding-auto-dismiss-covered';const status=covered?'no-owned-point':scenario==='hidden-control'?'hidden':scenario==='outside-control'?'outside-viewport':'owned';const blocker=covered?'onboarding':status==='owned'?'none':'unmeasured';const sampledPoint=opened&&scenario==='moving-refresh'?{...point,left:++actionSamples<3?actionSamples:3}:opened&&scenario==='never-stable-refresh'?{...point,left:++actionSamples}:point;
 if(scenario==='menu-failure-deadline'&&pillSamples===4)clock=deadline-1;
 return diagnostic?{sampleStatus:status,blocker,point:status==='owned'?sampledPoint:null}:status==='owned'?sampledPoint:null;},click:async options=>{
 clickCalls++;
 assert.equal(options.noWaitAfter,opened?undefined:true,'only the menu click skips the navigation wait');
 assert.equal(options.force,undefined);assert(options.timeout>=1&&options.timeout<=(opened?5000:15000));
 if(menuFailure && clickCalls===1) {
   const families={'menu-failure-target-closed':'TargetClosedError','menu-failure-protocol':'ProtocolError',
     'menu-failure-other':'PRIVATE_ERROR_NAME'};
   const error=new Error('PRIVATE native output, paths and prompts');
   error.name=families[scenario]??(scenario==='menu-failure-error'?'Error':'TimeoutError');
   if(scenario==='menu-failure-after-open'){opened=true;pillClicks++;}
   if(scenario==='menu-failure-owner-loss')owner=false;
   clock+=options.timeout;
   throw error;
 }
 if(scenario==='menu-click-uncertain')throw new Error('PRIVATE');if(opened){refreshClicks++; if(scenario==='startup-only-catalog')return; if(scenario==='uncertain')throw new Error('PRIVATE');
 const send=(dir,obj)=>session.emit('Network.webSocketFrame'+dir,{requestId:'socket',response:{opcode:1,payloadData:JSON.stringify(obj)}});
 if(scenario==='catalog-during-dispatch') {
   send('Sent',{jsonrpc:'2.0',id:90,method:'model.options',params:{profile:'default',explicit_only:true}});
   send('Received',{jsonrpc:'2.0',id:90,result:{providers:[{models:['qwen3.6']}]}});
 }
 send('Sent',{jsonrpc:'2.0',id:1,method:'model.options',params:{profile:'default',explicit_only:true,refresh:true}});
 send('Received',{jsonrpc:'2.0',id:1,result:{providers:[{models:['qwen3.6']}]}});
 }else{pillClicks++;if(scenario!=='menu-no-effect')opened=true;if(scenario==='owner-loss')owner=false;}}};
 const control={count:async()=>scenario==='duplicate'?2:1,isEnabled:async()=>scenario!=='disabled',elementHandle:async()=>handle,evaluate:async()=>true};
 const heldCover={dispose:async()=>{}};
 const choiceHandle={dispose:async()=>{},evaluate:async(fn,diagnostic)=>diagnostic?({sampleStatus:'owned',blocker:'none',point}):fn({isConnected:onboardingPresent}),click:async()=>{
   skipClicks++;if(scenario==='onboarding-uncertain')throw new Error('PRIVATE');
   if(scenario!=='onboarding-remains')onboardingPresent=false;
   if(scenario==='onboarding-owner-loss')owner=false;
 }};
 const choice={count:async()=>(scenario.startsWith('onboarding-auto-dismiss')||scenario.startsWith('onboarding-dismiss-before-click'))&&!onboardingPresent?0:scenario==='onboarding-missing-choice'?0:scenario==='onboarding-duplicate-choice'?2:1,
   isVisible:async()=>scenario!=='onboarding-pending-visible' || clock>=300,
   isEnabled:async()=>scenario!=='onboarding-disabled' && (scenario!=='onboarding-pending-enabled' || clock>=300)
     && !(scenario==='onboarding-choice-disabled-once' && ++choiceEnabledReads===3),elementHandle:async()=>{choiceAcquisitions++;return choiceHandle;},evaluate:async()=>{if(scenario==='onboarding-choice-replaced-once'&&choiceReplaced)return true;if(scenario.startsWith('onboarding-choice-replaced')){choiceReplaced=true;if(scenario.endsWith('owner-loss'))owner=false;return false;}if(scenario.startsWith('onboarding-dismiss-before-click')){onboardingPresent=false;return false;}return true;}};
 const cover={count:async()=>{if(scenario==='onboarding-cover-pending'&&++coverReads<3)return 0;if(scenario.startsWith('onboarding-auto-dismiss') && !coverDismissed){onboardingPresent=false;coverDismissed=true;}return onboardingPresent?(scenario==='onboarding-duplicate-cover'?2:1):0;},
   isVisible:async()=>onboardingPresent,getByRole:()=>choice,elementHandle:async()=>heldCover,
   evaluate:async()=>scenario!=='onboarding-replaced' && !(choiceReplaced&&scenario.endsWith('cover-loss'))
     && !(scenario==='onboarding-cover-replaced-once' && ++coverProofs===1)};
 const editor={count:async()=>1,elementHandle:async()=>editorHandle,evaluate:async()=>!(choiceReplaced&&scenario.endsWith('editor-loss')) && !(['onboarding-auto-dismiss-remount','onboarding-dismiss-before-click-remount'].includes(scenario)&&!onboardingPresent) && scenario!=='composer-changed' && !(scenario==='composer-remount' && clock>=100)};
 const row={...control,filter(){return this;},isVisible:async()=>true,
   evaluate:async()=>scenario!=='wrong-row-label',
   count:async()=>{rowReads++;return scenario==='wrong-row'?0:scenario==='duplicate-row'?2:
     scenario==='row-pending' && rowReads<3?0:1;}};
 const menu={filter(){return this;},count:async()=>opened?1:0,getByRole(_role,options){return options?.name?control:row;}};
 const roots={elementHandle:async()=>rootHandle,evaluate:async()=>!(choiceReplaced&&scenario.endsWith('root-loss')) && (scenario!=='root-remount' || clock<100),count:async()=>scenario==='missing-root' || scenario==='composer-pending' && clock<200?0:1,
 locator:()=>scenario==='missing-editor'?{...editor,count:async()=>0}:editor,
 getByRole(_role,options){
   if(options.name==='Open model picker')return {...control,count:async()=>scenario==='picker-only'?1:0};
   if(options.name==='Switch model')return {...control,count:async()=>0};
   if(options.name.source==='^Model · [^\\n]+')return {...control,count:async()=>scenario==='picker-only'?0:1};
   return {...control,count:async()=>scenario==='picker-only' || scenario==='label-variant'?0:scenario==='duplicate'?2:1};
 }};
 const page={evaluate:async()=>['startup-owner-loss','startup-url-change','startup-page-count'].includes(scenario) || scenario==='loading' || scenario==='document-pending' && clock<200?'loading':'complete',url:()=>{
 const base='file:///synthetic/resources/app.asar/dist/index.html';
 if(scenario==='startup-url-change' && clock>=200)return 'file:///synthetic/other.html';
 if((scenario==='warm-root'||scenario.startsWith('frame-transition-'))||scenario==='frame-fragment-missing')return base+'#/';
 if(scenario==='root-transition' && clock>=100)return base+'#/';
 if(scenario==='second-transition' && clock>=100 && clock<200)return base+'#/';
 if(scenario==='query-transition' && clock>=100)return base+'?profile=nan#/';
 if(scenario==='path-transition' && clock>=100)return 'file:///synthetic/resources/app.asar/dist/other.html';
 if(scenario==='hash-transition' && clock>=100)return base+'#/foreign';
 if(scenario==='post-freeze' && clock>=200)return base+'#/';
 return base;
 },locator(selector){return selector.includes('composer-root')?roots:selector.includes('data-glass-opaque')?cover:selector.includes('dialog')?{count:async()=>scenario==='modal'?1:0}:{filter(){return this;}};},getByRole:()=>menu,
 keyboard:{press:async key=>{assert.equal(key,'Escape');escapes++;if(scenario!=='menu-remains')opened=false;}},
 context:()=>({browser:()=>({contexts:()=>[{pages:()=>scenario==='startup-page-count' && clock>=200?[page,page]:pageReplacedByOwner||scenario==='page-replaced' && clock>=100?[{}]:[page]}]})})};
 const exports={};
 const context={exports,require:p=>require(p==='./hermes-catalog-readiness.cjs'?__dirname+'/hermes-catalog-readiness.cjs':p),
 process:{platform:'win32',env:{GITHUB_ACTIONS:'true',RUNNER_ENVIRONMENT:'github-hosted',RUNNER_OS:'Windows',FEASIBILITY_HERMES_READINESS_POLICY:'current-catalog'}},
 Date:{now:()=>clock},setTimeout:(fn,ms)=>{if(ms<=100 || scenario==='stalled-frame'){clock+=ms;fn();return null;}return setTimeout(fn,ms);},clearTimeout,URL,JSON,Number,Error,
 document,getComputedStyle:()=>({display:'block',visibility:'visible'})};
 vm.runInNewContext(fs.readFileSync(__dirname+'/hermes-windows-ready.cjs','utf8'),context);
 const facts=await exports.run(page,session,()=>{
   if(scenario==='owner-query-error')throw new Error('PRIVATE');
   if(scenario==='owner-query-exhausts-budget')clock=3001;
   if(scenario==='owner-query-replaces-page')pageReplacedByOwner=true;
   return owner && !(scenario==='startup-owner-loss' && clock>=200) && !(scenario==='stability-owner-loss' && clock>=100);
 },deadline,'default');
 assert(!JSON.stringify(facts).includes('PRIVATE'));
 return {facts,pillClicks,refreshClicks,escapes,skipClicks,rowReads,clickCalls,snapshotCalls,choiceAcquisitions};
}
// Execute the serialized browser callback without Node helper bindings.
function sampled(blocker) {
 const element={isConnected:true,ownerDocument:null,closest:()=>null,matches:()=>false,
 getAttribute:()=>null,checkVisibility:()=>true,clientWidth:20,clientHeight:20,clientLeft:0,clientTop:0,
 getBoundingClientRect:()=>({left:0,top:0,right:20,bottom:20,width:20,height:20}),contains:()=>false};
 const front={closest:selector=>blocker==='onboarding' && selector==='[data-glass-opaque][class~="z-(--z-onboarding)"]'
    || blocker==='modal' && selector==='[role="dialog"], [role="alertdialog"], [data-slot="dialog-overlay"]'?{}:null};
 const document={elementFromPoint:()=>blocker==='self'?element:front};element.ownerDocument=document;
 const exports={};vm.runInNewContext(fs.readFileSync(__dirname+'/hermes-windows-ready.cjs','utf8'),
   {exports,require:()=>({}),document,innerWidth:100,innerHeight:100,setTimeout});
 return exports.sample(element,true);
}
for(const blocker of ['onboarding','modal','other']) {
 const result=sampled(blocker);assert.equal(result.sampleStatus,'no-owned-point');assert.equal(result.blocker,blocker);
 assert.equal(result.point,null);assert(!JSON.stringify(result).includes('z-onboarding'));
}
assert.equal(sampled('forged-onboarding').blocker,'other');
assert.equal(sampled('self').sampleStatus,'owned');
// The frozen row label adds reasoning metadata without changing the model name.
const {modelRowLabel,menuClickErrorFamily}=require('./hermes-windows-ready.cjs');
for(const name of ['PRIVATE','constructor','__proto__',null,undefined])
 assert.equal(menuClickErrorFamily({name}),'other');
assert.equal(menuClickErrorFamily({get name(){throw new Error('PRIVATE');}}),'other');
const text=value=>({nodeType:3,textContent:value});
const meta={nodeType:1,tagName:'SPAN',textContent:' Medium',classList:{contains:c=>c==='text-(--ui-text-tertiary)'}};
function modelElement(children,slot='dropdown-menu-sub-trigger',role='menuitem') {
 return {getAttribute:key=>key==='data-slot'?slot:role,
   querySelectorAll:()=>[{childNodes:children}]};
}
assert.equal(modelRowLabel(modelElement([text('Qwen3.6'),meta])),true);
assert.equal(modelRowLabel(modelElement([{nodeType:1,tagName:'MARK',textContent:'Qwen'},text('3.6'),meta])),true);
for(const element of [modelElement([text('Qwen3.6 27B'),meta]),modelElement([text('Qwen3.6-fast')]),
 modelElement([text('Qwen3.6')],'dropdown-menu-item'),modelElement([text('Qwen3.6')],undefined,'button'),
 modelElement([text('Qwen3.6'),{...meta,tagName:'A'}])]) assert.equal(modelRowLabel(element),false);
(async()=>{
 for(const scenario of ['composer-pending','document-pending']) assert.equal((await trial(scenario)).facts.stage,'ready');
 for(const scenario of ['moving-refresh','never-stable-refresh']) {
  const result=await trial(scenario);
  assert.equal(result.refreshClicks,scenario==='moving-refresh'?1:0);
  assert.equal(result.facts.stage==='ready',scenario==='moving-refresh');
 }
 const transientFrame=await trial('frame-request-recover');
 assert.equal(transientFrame.facts.stage,'ready');assert.equal(transientFrame.facts.frameRequestRetries,2);
 assert.equal(transientFrame.pillClicks,1);assert.equal(transientFrame.refreshClicks,1);
 const lostFrame=await trial('frame-request-owner-loss');
 assert.equal(lostFrame.facts.guardFailure,'ownership-lost');assert.equal(lostFrame.pillClicks,0);
 assert.equal(lostFrame.facts.frameRequestRetries,undefined);
 const exhaustedFrames=await trial('frame-request-error');
 assert.equal(exhaustedFrames.facts.frameRequestRetries,64);assert.equal(exhaustedFrames.pillClicks,0);
 const transitioned=await trial('frame-transition-race');
 assert.equal(transitioned.facts.stage,'ready');assert.equal(transitioned.facts.frameTransitionWaited,true);
 const reloaded=await trial('frame-transition-reload');assert.notEqual(reloaded.facts.stage,'ready');assert.equal(reloaded.pillClicks,0);
 for(const [scenario,phase]of [['frame-request-error','frame-request'],['owner-query-error','ownership']]) {
  const result=await trial(scenario);assert.equal(result.facts.queryFailure,phase);assert.equal(result.pillClicks,0);
 }
 assert.equal((await trial('catalog-during-dispatch')).facts.stage,'ready');
 const startupTraffic=await trial('catalog-during-preclick');
 assert.equal(startupTraffic.facts.stage,'ready','catalog-during-preclick');assert.equal(startupTraffic.refreshClicks,1);
 assert.equal(startupTraffic.facts.catalogState,'verified');
 const staleCatalog=await trial('startup-only-catalog');
 assert.notEqual(staleCatalog.facts.stage,'ready');assert.equal(staleCatalog.refreshClicks,1);
 assert.equal(staleCatalog.facts.catalogVerified,false);
 assert.equal(staleCatalog.facts.catalogState,'awaiting-request');
 const good=await trial('good');assert.equal(good.facts.stage,'ready');assert.equal(good.pillClicks,1);assert.equal(good.refreshClicks,1);assert.equal(good.escapes,1);
 const noEffect=await trial('menu-no-effect');
 assert.notEqual(noEffect.facts.stage,'ready');assert.equal(noEffect.clickCalls,1);
 assert.equal(noEffect.refreshClicks,0);assert.equal(noEffect.escapes,0);
 assert.equal(noEffect.facts.clickFailure,undefined,'returned click still needs native menu effect');
 const delayedMenu=await trial('menu-failure-delayed-open');
 assert.equal(delayedMenu.facts.stage,'ready');
 assert.equal(delayedMenu.facts.menuOpened,true);
 assert.equal(delayedMenu.facts.menuClickRecovered,true);
 assert.equal(delayedMenu.clickCalls,2);
 assert.equal(delayedMenu.pillClicks,1);
 assert.equal(delayedMenu.refreshClicks,1);
 assert.equal(delayedMenu.escapes,1);
 assert.equal(delayedMenu.facts.clickFailure.postFailure.menuCount,1);
 for(const [scenario,guardFailure,post] of [
   ['menu-failure-settle-owner-loss','ownership-lost',{documentSame:true,rootConnected:true,rootSame:true,controlConnected:true,controlSame:true}],
   ['menu-failure-settle-document-loss',null,{documentSame:false,rootConnected:true,rootSame:false,controlConnected:true,controlSame:false}],
   ['menu-failure-settle-control-loss',null,{documentSame:true,rootConnected:true,rootSame:true,controlConnected:false,controlSame:false}],
 ]) {
   const result=await trial(scenario),failure=result.facts.clickFailure;
   assert.equal(result.facts.stage,'menu',scenario);
   assert.equal(result.facts.errorCategory,'menu-unavailable',scenario);
   assert.equal(result.facts.guardFailure,guardFailure,scenario);
   assert.equal(result.facts.menuClickRecovered,undefined,scenario);
   assert.equal(result.facts.menuOpened,false,scenario);
   assert.equal(result.clickCalls,1,scenario);
   assert.equal(result.refreshClicks,0,scenario);assert.equal(result.escapes,0,scenario);
   assert.equal(result.snapshotCalls,2,scenario);
   assert.equal(failure.errorFamily,'timeout',scenario);
   assert.equal(failure.postFailure.status,'observed',scenario);
   assert.equal(failure.postFailure.menuCount,0,scenario);
   for(const [key,value] of Object.entries(post))assert.equal(failure.postFailure[key],value,`${scenario}:${key}`);
 }
 let menuFailureFixture;
 for(const [scenario,family,postStatus] of [
  ['menu-failure-before-open','timeout','observed'],
  ['menu-failure-target-closed','target-closed','unavailable'],['menu-failure-protocol','protocol','observed'],
  ['menu-failure-error','error','observed'],['menu-failure-other','other','observed'],
  ['menu-failure-observer-throw','timeout','unavailable'],['menu-failure-owner-loss','timeout','unavailable'],
  ['menu-failure-root-loss','timeout','observed'],['menu-failure-control-loss','timeout','observed'],
  ['menu-failure-foreign-document','timeout','observed'],
  ['menu-failure-deadline','timeout','unavailable'],
 ]) {
  const result=await trial(scenario),failure=result.facts.clickFailure;
  assert.equal(result.facts.stage,'menu',scenario);
  assert.equal(result.facts.errorCategory,scenario==='menu-failure-before-open'?'menu-timeout':'menu-unavailable',scenario);
  assert.equal(result.facts.actionObservation.sampleStatus,'click-failed',scenario);
  assert.equal(result.facts.guardFailure,null,'post-failure observer preserves original guard facts');
  assert.equal(result.clickCalls,1,scenario);
  assert.equal(result.refreshClicks,0);assert.equal(result.escapes,0);
  assert.equal(result.facts.menuOpened,false);assert.equal(result.facts.catalogVerified,false);
  assert.equal(failure.errorFamily,family,scenario);assert.equal(failure.postFailure.status,postStatus,scenario);
  assert.equal(failure.budgetMs,Math.min(15000,Math.max(1,failure.remainingBeforeMs)),scenario);
  assert.equal(failure.elapsedMs,failure.budgetMs,scenario);
  for(const key of ['remainingBeforeMs','remainingAfterMs','elapsedMs'])
   assert(Number.isInteger(failure[key])&&failure[key]>=0&&failure[key]<=120000,scenario);
  assert(result.snapshotCalls<=(scenario==='menu-failure-before-open'?11:1),scenario);
  if(postStatus==='observed') {
   assert.equal(failure.postFailure.documentSame,scenario!=='menu-failure-foreign-document');
   assert.equal(failure.postFailure.menuCount,scenario==='menu-failure-after-open'?1:0);
   assert.equal(failure.postFailure.rootConnected,scenario!=='menu-failure-root-loss');
   assert.equal(failure.postFailure.rootSame,!['menu-failure-root-loss','menu-failure-foreign-document'].includes(scenario));
   assert.equal(failure.postFailure.controlConnected,!['menu-failure-root-loss','menu-failure-control-loss'].includes(scenario));
   assert.equal(failure.postFailure.controlSame,!['menu-failure-root-loss','menu-failure-control-loss','menu-failure-foreign-document'].includes(scenario));
  } else assert.deepEqual(JSON.parse(JSON.stringify(failure.postFailure)),{status:'unavailable'});
  if(scenario==='menu-failure-deadline') {
   assert.equal(failure.budgetMs,1);assert.equal(failure.remainingAfterMs,0);assert.equal(result.snapshotCalls,0);
  }
  if(scenario==='menu-failure-before-open')menuFailureFixture=result.facts;
 }
 const recoveredMenu=await trial('menu-failure-after-open');
 assert.equal(recoveredMenu.facts.stage,'ready');
 assert.equal(recoveredMenu.facts.menuClickRecovered,true);
 assert.equal(recoveredMenu.pillClicks,1,'an ambiguous successful toggle is never repeated');
 assert.equal(recoveredMenu.refreshClicks,1);
 assert.equal(recoveredMenu.escapes,1);
 assert.equal(recoveredMenu.facts.clickFailure.postFailure.menuCount,1);
 if(process.argv[2])fs.writeFileSync(process.argv[2],JSON.stringify(menuFailureFixture)+'\n',{mode:0o600});
 const pending=await trial('row-pending');assert.equal(pending.facts.stage,'ready');assert.equal(pending.rowReads,3);
 assert.equal(pending.refreshClicks,1);assert.equal(pending.escapes,1);
 for(const scenario of ['duplicate-row','wrong-row-label']) {
   const result=await trial(scenario);assert.equal(result.facts.catalogVerified,true);
   assert.equal(result.facts.modelRowVerified,false);assert.equal(result.refreshClicks,1);assert.equal(result.escapes,0);
 }
 for(const s of ['covered','hidden-control','outside-control','duplicate','disabled','modal']){const r=await trial(s);assert.equal(r.pillClicks,0);assert.equal(r.refreshClicks,0);assert.notEqual(r.facts.stage,'ready');}
 const lost=await trial('owner-loss');assert.equal(lost.refreshClicks,0);assert.equal(lost.escapes,0);
 const uncertain=await trial('uncertain');assert.equal(uncertain.refreshClicks,1);assert.equal(uncertain.escapes,0);assert.notEqual(uncertain.facts.stage,'ready');
 for(const s of ['wrong-row','menu-remains','composer-changed'])assert.notEqual((await trial(s)).facts.stage,'ready');
 for(const scenario of ['missing-root','missing-editor','picker-only','label-variant','loading']) {
   const result=await trial(scenario);
   assert.equal(result.pillClicks,0);assert.equal(result.refreshClicks,0);
   assert.equal(result.facts.guardFailure,'deadline-expired');
   const sample=result.facts.composerObservation;
   assert(sample);assert.equal(sample.roots,scenario==='missing-root'?0:1);
   if(scenario==='picker-only') {
     assert.equal(sample.pickerButtons,1);assert.equal(sample.expectedModelPills,0);
     assert.equal(sample.modelPills,0);
   }
   if(scenario==='label-variant') {
     assert.equal(sample.modelPills,1);assert.equal(sample.expectedModelPills,0);
   }
   if(scenario==='loading')assert.equal(sample.readyState,'loading');
 }
 const ownerLost=await trial('startup-owner-loss');
 assert.equal(ownerLost.facts.guardFailure,'ownership-lost');assert.equal(ownerLost.pillClicks,0);
 assert.equal((await trial('owner-loss')).facts.guardFailure,'ownership-lost');
 const exhausted=await trial('owner-query-exhausts-budget');
 assert.equal(exhausted.facts.guardFailure,'deadline-expired');
 assert.equal(exhausted.facts.composerObservation,null);
 assert.equal(exhausted.pillClicks,0);assert.equal(exhausted.refreshClicks,0);
 const replacedByOwner=await trial('owner-query-replaces-page');
 assert.equal(replacedByOwner.facts.composerObservation,null);
 assert.equal(replacedByOwner.facts.guardFailure,'url-changed');
 assert.equal(replacedByOwner.pillClicks,0);assert.equal(replacedByOwner.refreshClicks,0);
 for(const [scenario,reason] of [['startup-url-change','url-changed'],['startup-page-count','page-count']]) {
   const result=await trial(scenario);assert.equal(result.facts.guardFailure,reason);
   assert.equal(result.pillClicks,0);assert.equal(result.refreshClicks,0);
 }
 for(const scenario of ['root-transition','warm-root']) {
 const result=await trial(scenario);assert.equal(result.facts.stage,'ready',scenario);assert.equal(result.pillClicks,1);assert.equal(result.refreshClicks,1);
 }
 for(const scenario of ['query-transition','path-transition','hash-transition','second-transition','post-freeze','reload','frame-replaced','page-replaced','composer-remount','root-remount','stability-owner-loss','stalled-frame','frame-url-mismatch','frame-fragment-mismatch','frame-fragment-invalid','frame-fragment-missing']) {
 const result=await trial(scenario);assert.notEqual(result.facts.stage,'ready',scenario);assert.equal(result.pillClicks,0,scenario);assert.equal(result.refreshClicks,0,scenario);
 }
 const covered=await trial('covered');
 assert.equal(covered.facts.stage,'onboarding');assert.equal(covered.facts.onboardingSkipped,false);
 assert.equal(covered.skipClicks,0);
 for(const scenario of ['onboarding-late-cover','onboarding-auto-dismiss-reappears']) {
  const result=await trial(scenario);
  assert.equal(result.facts.stage,'ready',scenario);
  assert.equal(result.skipClicks,1);assert.equal(result.pillClicks,1);assert.equal(result.refreshClicks,1);
 }
 const lateLost=await trial('onboarding-late-owner-loss');
 assert.notEqual(lateLost.facts.stage,'ready');assert.equal(lateLost.skipClicks,0);assert.equal(lateLost.pillClicks,0);
 const returned=await trial('onboarding-return-after-skip');
 assert.notEqual(returned.facts.stage,'ready');assert.equal(returned.skipClicks,1);assert.equal(returned.pillClicks,0);
 const autoDismissed=await trial('onboarding-auto-dismiss');
 assert.equal(autoDismissed.facts.stage,'ready');assert.equal(autoDismissed.skipClicks,0);
 assert.equal(autoDismissed.facts.onboardingSkipped,false);
 for(const scenario of ['onboarding-auto-dismiss-remount','onboarding-auto-dismiss-covered']) {
  const rejected=await trial(scenario);assert.notEqual(rejected.facts.stage,'ready');
  assert.equal(rejected.skipClicks,0);assert.equal(rejected.pillClicks,0);
 }
 const resettled=await trial('onboarding-choice-replaced-once');
 assert.equal(resettled.facts.stage,'ready');
 assert.equal(resettled.facts.onboardingReacquisitions,1);
 assert.equal(resettled.choiceAcquisitions,2);
 assert.equal(resettled.skipClicks,1);assert.equal(resettled.pillClicks,1);assert.equal(resettled.refreshClicks,1);
 for(const suffix of ['', '-owner-loss', '-cover-loss', '-editor-loss', '-root-loss', '-frame-loss']) {
   const result=await trial('onboarding-choice-replaced'+suffix);
   assert.equal(result.skipClicks,0);assert.equal(result.pillClicks,0);assert.equal(result.refreshClicks,0);
   if(suffix==='') {
     assert.equal(result.facts.errorCategory,'onboarding-control-replaced');
     assert.equal(result.facts.onboardingReacquisitions,3);
     assert.equal(result.choiceAcquisitions,4);
     assert.equal(result.facts.onboardingCustodyVerified,true);
     assert.equal(result.facts.actionObservation.sampleStatus,'control-replaced');
   } else {
     assert.notEqual(result.facts.errorCategory,'onboarding-control-replaced',suffix);
     assert.equal(result.facts.onboardingCustodyVerified,undefined,suffix);
   }
 }
 for(const scenario of ['onboarding-cover-replaced-once','onboarding-choice-disabled-once']) {
   const result=await trial(scenario);
   assert.equal(result.facts.stage,'ready',scenario);
   assert.equal(result.facts.onboardingReacquisitions,1,scenario);
   assert.equal(result.skipClicks,1);assert.equal(result.pillClicks,1);assert.equal(result.refreshClicks,1);
 }
 const rerendering=await trial('onboarding-replaced');
 assert.equal(rerendering.facts.onboardingReacquisitions,3);assert.equal(rerendering.skipClicks,0);
 const disappeared=await trial('onboarding-dismiss-before-click');
 assert.equal(disappeared.facts.stage,'ready');assert.equal(disappeared.skipClicks,0);
 assert.equal(disappeared.facts.onboardingSkipped,false);
 const disappearedRemount=await trial('onboarding-dismiss-before-click-remount');
 assert.notEqual(disappearedRemount.facts.stage,'ready');assert.equal(disappearedRemount.skipClicks,0);
 assert.equal(disappearedRemount.pillClicks,0);
 const skipped=await trial('onboarding-success');
 assert.equal(skipped.facts.stage,'ready');assert.equal(skipped.facts.onboardingSkipped,true);
 assert.equal(skipped.skipClicks,1);assert.equal(skipped.pillClicks,1);assert.equal(skipped.refreshClicks,1);
 for(const scenario of ['onboarding-pending-enabled','onboarding-pending-visible','onboarding-cover-pending']) {
   const result=await trial(scenario);
   assert.equal(result.facts.stage,'ready',scenario);
   assert.equal(result.skipClicks,1);assert.equal(result.pillClicks,1);assert.equal(result.refreshClicks,1);
 }
 for(const scenario of ['onboarding-missing-choice','onboarding-duplicate-choice','onboarding-duplicate-cover','onboarding-disabled','onboarding-replaced']) {
   const result=await trial(scenario);assert.equal(result.skipClicks,0,scenario);
   assert.equal(result.pillClicks,0);assert.equal(result.refreshClicks,0);assert.equal(result.facts.onboardingSkipped,false);
   const observation=result.facts.onboardingObservation;
   assert(observation,scenario);
   if(scenario==='onboarding-missing-choice')assert.equal(observation.choiceCount,0);
   if(scenario==='onboarding-duplicate-choice')assert.equal(observation.choiceCount,2);
   if(scenario==='onboarding-disabled')assert.equal(observation.choiceEnabled,false);
   assert(!JSON.stringify(observation).includes('PRIVATE'));
 }
 for(const scenario of ['onboarding-uncertain','onboarding-remains','onboarding-owner-loss']) {
   const result=await trial(scenario);assert.equal(result.skipClicks,1,scenario);
   assert.equal(result.pillClicks,0);assert.equal(result.refreshClicks,0);assert.equal(result.facts.onboardingSkipped,false);
 }
 for(const [scenario,status] of [['hidden-control','hidden'],['outside-control','outside-viewport'],['menu-click-uncertain','click-failed']]) {
 const result=await trial(scenario);assert.equal(result.facts.actionObservation.sampleStatus,status);
 assert.equal(result.refreshClicks,0);assert.equal(result.facts.menuOpened,false);
 }
 console.log('PASS Windows ordinary catalog UI behavioral guards');
})().catch(error=>{console.error(error);process.exitCode=1;});
