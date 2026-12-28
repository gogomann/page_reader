import {afterEach,beforeEach,describe,expect,it,vi} from 'vitest';
import {mount,flushPromises,type VueWrapper} from '@vue/test-utils';
import {nextTick} from 'vue';
import BlockWorkspace from './BlockWorkspace.vue';
import AnnotatedEditor from './AnnotatedEditor.vue';
import type {BlockWorkspace as Data,Settings} from './types';
const mocks=vi.hoisted(()=>({invoke:vi.fn(),save:vi.fn(),open:vi.fn(),select:vi.fn(),context:vi.fn()}));
vi.mock('@tauri-apps/plugin-dialog',()=>({save:mocks.save,open:mocks.open}));
vi.mock('@tauri-apps/api/core',()=>({invoke:mocks.invoke}));
vi.mock('./AnnotatedEditor.vue',()=>({default:{name:'AnnotatedEditor',props:['modelValue','marks','disabled','readOnly','canSplit','canRenderSelection','documentId'],emits:['selection','splitSelection','renderSelection','error'],methods:{select:(...args:unknown[])=>mocks.select(...args),openContextMenu:(...args:unknown[])=>mocks.context(...args)},template:'<pre class="block-editor">{{ modelValue }}</pre>'}}));
const settings:Settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false};
function fixture():Data {return {generation:0,revision:0,currentRevision:0,stale:false,canUndo:false,canRedo:false,characters:[],blocks:[{id:'b1',startByte:0,endByte:15,text:'😀 eins\n\nzwei',characterId:null,direction:'',pace:1,pauseMs:0,reviewRequired:false}]};}
let wrapper:VueWrapper;
async function start(data=fixture()) {mocks.invoke.mockResolvedValue(data);wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Testtext',settings}});await flushPromises();return wrapper;}
beforeEach(()=>{vi.clearAllMocks();vi.spyOn(HTMLMediaElement.prototype,'play').mockResolvedValue(undefined);URL.createObjectURL=vi.fn(()=> 'blob:test-audio');URL.revokeObjectURL=vi.fn();});afterEach(()=>{wrapper?.unmount();vi.unstubAllGlobals();});
describe('Blöcke und Stimmen',()=>{
 it('splits all speaker labels through one undoable block operation',async()=>{
  const data=fixture();data.blocks[0]!.text='[Mara] Hallo.\n[Matt] Antwort.';data.blocks[0]!.endByte=new TextEncoder().encode(data.blocks[0]!.text).length;
  mocks.invoke.mockImplementation(async cmd=>cmd==='get_block_workspace'?data:cmd==='edit_blocks'?{...data,generation:1,blocks:[data.blocks[0]!,{...data.blocks[0]!,id:'b2',text:'[Matt] Antwort.'}]}:[]);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Testtext',settings}});await flushPromises();
  await wrapper.get('.split-all-speakers').trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:0,operation:{kind:'splitSpeakers'}});
  expect(wrapper.text()).toContain('1 neue Blöcke');
 });
 it('loads a persisted workspace and sends exact Unicode split offsets',async()=>{
  await start();expect(mocks.invoke).toHaveBeenCalledWith('get_block_workspace',{documentId:'d1'});
  expect(wrapper.findComponent(AnnotatedEditor).props('readOnly')).toBe(true);
  wrapper.findComponent(AnnotatedEditor).vm.$emit('selection',{from:3,to:7});await flushPromises();
  await wrapper.get('.block-split-actions .primary').trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:0,operation:{kind:'split',blockId:'b1',startByte:5,endByte:9}});
 });
 it('offers paragraph split and prevents stale edits until explicit sync',async()=>{
  const data=fixture();data.stale=true;data.currentRevision=1;await start(data);
  expect(wrapper.text()).toContain('Die Lesefassung wurde geändert');
  expect(wrapper.findAll('button').find(b=>b.text()==='An Absätzen teilen')!.attributes('disabled')).toBeDefined();
  await wrapper.get('.block-stale .primary').trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:1,operation:{kind:'sync'}});
 });
 it('merges adjacent blocks without a keep-figure choice and explains audio deletion',async()=>{
  const data=fixture();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:24,text:'Noch mehr'});
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='get_block_workspace'?data:cmd==='edit_blocks'?{...data,generation:1,blocks:[{...data.blocks[0]!,endByte:24,text:'😀 eins\n\nzweiNoch mehr',characterId:null}]}:[]);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Testtext',settings}});await flushPromises();
  expect(wrapper.find('.block-split-actions').text()).toContain('Audiodateien beider Blöcke entfernt');
  expect(wrapper.find('.block-split-actions input[type=checkbox]').exists()).toBe(false);
  await wrapper.findAll('.block-split-actions button').find(button=>button.text()==='Mit nächstem Block verbinden')!.trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:0,operation:{kind:'merge',blockId:'b1'}});
 });
 it('opens the separate figure workspace instead of editing figures in a block',async()=>{
  await start();await wrapper.findAll('button').find(b=>b.text()==='Figuren & Stimmen ↗')!.trigger('click');
  expect(wrapper.emitted('characters')).toHaveLength(1);
  expect(wrapper.find('#character-name').exists()).toBe(false);
 });
 it('blocks navigation with unsaved settings, preserves failed drafts and flushes them before close',async()=>{
  await start(voiced());await wrapper.get('.edit-block-assignment').trigger('click');await wrapper.get('#block-direction').setValue('traurig');
  expect(wrapper.emitted('busy')!.slice(-1)[0]).toEqual([true]);
  mocks.invoke.mockRejectedValue('Speicherfehler');await wrapper.get('.block-settings form').trigger('submit');await flushPromises();
  expect((wrapper.get('#block-direction').element as HTMLTextAreaElement).value).toBe('traurig');expect(wrapper.emitted('error')!.slice(-1)[0]).toEqual(['Speicherfehler']);
  mocks.invoke.mockResolvedValue({...fixture(),generation:1,blocks:[{...fixture().blocks[0]!,direction:'traurig'}]});
  await (wrapper.vm as unknown as {flushPending:()=>Promise<void>}).flushPending();await flushPromises();expect(wrapper.emitted('busy')!.slice(-1)[0]).toEqual([false]);
 });
 it('returns to text editing only after finishing the pending block save',async()=>{
  await start(voiced());await wrapper.get('.edit-block-assignment').trigger('click');await wrapper.get('#block-direction').setValue('ruhig');
  mocks.invoke.mockResolvedValue({...fixture(),generation:1,blocks:[{...fixture().blocks[0]!,direction:'ruhig'}]});
  await wrapper.get('.edit-current-text').trigger('click');await flushPromises();
  expect(wrapper.emitted('editText')).toEqual([[{startByte:0,endByte:15}]]);expect(wrapper.emitted('busy')!.slice(-1)[0]).toEqual([false]);
 });
 it('opens the exact block in text checking from its pencil',async()=>{
  await start();await wrapper.get('.edit-block-text').trigger('click');await flushPromises();
  expect(wrapper.emitted('editText')).toEqual([[{startByte:0,endByte:15}]]);
 });
 it('keeps the figure choice and block directions independently',async()=>{
  await start(voiced());await wrapper.get('.edit-block-assignment').trigger('click');await wrapper.get('#block-direction').setValue('langsamer');
  expect((wrapper.get('#block-character').element as HTMLSelectElement).value).toBe('c1');
  expect((wrapper.get('#block-direction').element as HTMLTextAreaElement).value).toBe('langsamer');
 });
 it('selects a block from its text and keeps the compact configured figure voice ready',async()=>{
  const data=voiced();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:30,text:'Zweiter Block'});
  await start(data);await wrapper.get('.block-prose').trigger('mouseup');await flushPromises();
  expect(wrapper.find('#block-character').exists()).toBe(false);expect((wrapper.get('#block-character-quick').element as HTMLSelectElement).value).toBe('c1');expect(wrapper.get('.render-block').attributes('disabled')).toBeUndefined();
 });
});

function voiced():Data {const d=fixture();d.characters=[{id:'c1',name:'Erzähler',provider:'OpenAI',model:'gpt-4o-mini-tts',voiceId:'coral',pace:1,pauseMs:0}];d.blocks[0]!.characterId='c1';return d;}
function audioMocks(data=voiced()) {mocks.invoke.mockImplementation(async cmd=>{if(cmd==='get_block_workspace' || cmd==='edit_blocks') return data;if(cmd==='list_audio') return [];if(cmd==='render_audio') return 'take1';if(cmd==='read_audio') return new ArrayBuffer(44);});}
describe('Echte TTS-Bedienung',()=>{
 it('renders eligible blocks in order, activates each new take, and skips an existing current recording',async()=>{
  const data=voiced();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:29,text:'Nächster Block'});data.blocks.push({...data.blocks[0]!,id:'b3',startByte:29,endByte:43,text:'Letzter Block'});
  const events:string[]=[];
  mocks.invoke.mockImplementation(async (cmd:string,args:any)=>{
   if(cmd==='get_block_workspace')return data;
   if(cmd==='get_voice_library')return {sampleText:'',voices:[],samples:[]};
   if(cmd==='list_document_audio')return [{id:'old',blockId:'b1',active:true,current:true,input:{scope:'block'}}];
   if(cmd==='render_audio'){events.push(`render:${args.blockId}`);return `take-${args.blockId}`;}
   if(cmd==='activate_audio'){events.push(`activate:${args.blockId}:${args.takeId}`);return;}
   return [];
  });
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  await wrapper.get('.render-all-blocks').trigger('click');await flushPromises();
  expect(events).toEqual(['render:b2','activate:b2:take-b2','render:b3','activate:b3:take-b3']);
  expect(mocks.invoke).toHaveBeenCalledWith('render_audio',{documentId:'d1',blockId:'b2',character:null,previewText:null,expectedGeneration:0,expectedRevision:0});
  expect(wrapper.text()).toContain('2 von 2 offenen Blöcken vertont');
 });
 it('renders only arbitrary marked blocks and changes the batch action label',async()=>{
  const data=voiced();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:29,text:'Nicht markiert'});data.blocks.push({...data.blocks[0]!,id:'b3',startByte:29,endByte:43,text:'Wieder markiert'});
  mocks.invoke.mockImplementation(async(cmd:string,args:any)=>cmd==='get_block_workspace'?data:cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[]}:cmd==='list_document_audio'||cmd==='list_audio'?[]:cmd==='render_audio'?`take-${args.blockId}`:undefined);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  const boxes=wrapper.findAll('.batch-block-select input');await boxes[0]!.setValue(true);await boxes[2]!.setValue(true);
  expect(wrapper.get('.render-all-blocks').text()).toBe('Markierte Blöcke vertonen');expect(wrapper.text()).toContain('2 markiert');
  await wrapper.get('.render-all-blocks').trigger('click');await flushPromises();
  expect(mocks.invoke.mock.calls.filter(([cmd])=>cmd==='render_audio').map(([,args])=>args.blockId)).toEqual(['b1','b3']);
  await wrapper.get('.clear-block-selection').trigger('click');expect(wrapper.get('.render-all-blocks').text()).toBe('Alle Blöcke vertonen');
 });
 it('confirms an existing named figure when marked batch rendering starts',async()=>{
  let data=voiced();data.blocks[0]!.reviewRequired=true;
  mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{
   if(cmd==='get_block_workspace')return data;
   if(cmd==='get_voice_library')return {sampleText:'',voices:[],samples:[]};
   if(cmd==='edit_blocks'){data={...data,generation:1,blocks:data.blocks.map(block=>args.operation.blockIds.includes(block.id)?{...block,reviewRequired:false}:block)};return data;}
   if(cmd==='list_document_audio'||cmd==='list_audio')return [];
   if(cmd==='render_audio')return `take-${args.blockId}`;
  });
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  await wrapper.get('.batch-block-select input').setValue(true);await wrapper.get('.render-all-blocks').trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:0,operation:{kind:'confirmAssignments',blockIds:['b1']}});
  expect(mocks.invoke).toHaveBeenCalledWith('render_audio',expect.objectContaining({blockId:'b1',expectedGeneration:1}));
 });
 it('persists hidden blocks and skips them in the batch',async()=>{
  let data=voiced();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:29,text:'Nicht sprechen'});
  mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{
   if(cmd==='get_block_workspace')return data;
   if(cmd==='get_voice_library')return {sampleText:'',voices:[],samples:[]};
   if(cmd==='edit_blocks'){data={...data,generation:1,blocks:data.blocks.map(block=>block.id===args.operation.blockId?{...block,excluded:args.operation.excluded}:block)};return data;}
   if(cmd==='list_document_audio'||cmd==='list_audio')return [];
   if(cmd==='render_audio')return `take-${args.blockId}`;
  });
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  await wrapper.findAll('.exclude-block')[1]!.trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',expect.objectContaining({operation:{kind:'setExcluded',blockId:'b2',excluded:true}}));
  await wrapper.get('.render-all-blocks').trigger('click');await flushPromises();
  expect(mocks.invoke.mock.calls.filter(([cmd])=>cmd==='render_audio').map(([,args])=>args.blockId)).toEqual(['b1']);
 });
 it('stops the sequential batch after the current provider request',async()=>{
  const data=voiced();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:29,text:'Nächster Block'});
  let finishFirst!:(id:string)=>void;const first=new Promise<string>(resolve=>{finishFirst=resolve;});
  mocks.invoke.mockImplementation(async (cmd:string,args:any)=>cmd==='get_block_workspace'?data:cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[]}:cmd==='list_document_audio'||cmd==='list_audio'?[]:cmd==='render_audio'&&args.blockId==='b1'?first:cmd==='render_audio'?'take-b2':undefined);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  await wrapper.get('.render-all-blocks').trigger('click');await nextTick();
  expect(wrapper.get('.batch-progress').text()).toContain('0 / 2');
  await wrapper.get('.cancel-batch').trigger('click');finishFirst('take-b1');await flushPromises();
  expect(mocks.invoke.mock.calls.filter(([cmd])=>cmd==='render_audio')).toHaveLength(1);
  expect(wrapper.text()).toContain('Nach dem aktuellen Block gestoppt');
 });
 it('stops at a provider error without starting later blocks',async()=>{
  const data=voiced();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:29,text:'Nächster Block'});
  mocks.invoke.mockImplementation(async (cmd:string)=>cmd==='get_block_workspace'?data:cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[]}:cmd==='list_document_audio'||cmd==='list_audio'?[]:cmd==='render_audio'?Promise.reject('Provider offline'):undefined);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  await wrapper.get('.render-all-blocks').trigger('click');await flushPromises();
  expect(mocks.invoke.mock.calls.filter(([cmd])=>cmd==='render_audio')).toHaveLength(1);
  expect(wrapper.emitted('error')!.slice(-1)[0]![0]).toContain('Block 1');
  expect(wrapper.text()).toContain('0 von 2 offenen Blöcken vertont');
 });
 it('places a provider tag at the Unicode cursor without changing the reading text',async()=>{
  const data=fixture();data.characters=[{id:'c1',name:'Anna',provider:'profile:eleven',model:'eleven_v3',voiceId:'voice-1',pace:1,pauseMs:0}];data.blocks[0]!.characterId='c1';
  const configured={...settings,ttsProfiles:[{id:'eleven',name:'Eleven',adapter:'elevenlabs' as const,baseUrl:'https://api.elevenlabs.io/v1',model:'eleven_v3',voiceId:'voice-1',format:'wav',tags:['<break time="1.0s" />']}]};
  mocks.invoke.mockResolvedValue(data);wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings:configured}});await flushPromises();
  await wrapper.get('.edit-block-assignment').trigger('click');
  wrapper.findComponent(AnnotatedEditor).vm.$emit('selection',{from:2,to:2});await flushPromises();
  await wrapper.get('#block-cue').setValue('<break time="1.0s" />');await wrapper.findAll('.block-cues button').find(b=>b.text()==='Tag am Cursor setzen')!.trigger('click');
  expect(wrapper.findComponent(AnnotatedEditor).props('modelValue')).toBe('😀 eins\n\nzwei');
  expect(wrapper.findComponent(AnnotatedEditor).props('marks')[0].label).toContain('Anna');
  await wrapper.get('.block-settings form').trigger('submit');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:0,operation:expect.objectContaining({cues:[{atByte:4,tag:'<break time="1.0s" />',provider:'profile:eleven',characterId:'c1'}],overrideCues:true})});
 });
 it('creates no voice samples in a project and only offers project figures',async()=>{
  await start();audioMocks();
  expect(wrapper.find('.preview-voice').exists()).toBe(false);expect(wrapper.find('#voice-preview-text').exists()).toBe(false);
  expect(wrapper.find('#block-provider').exists()).toBe(false);expect(wrapper.find('#block-voice').exists()).toBe(false);expect(wrapper.get('#block-character-quick').findAll('option')).toHaveLength(1);
  expect(mocks.invoke.mock.calls.some(([cmd])=>cmd==='render_audio' || cmd==='render_voice_sample')).toBe(false);
 });
 it('renders only the selected block and preserves earlier takes with a visible stale label',async()=>{
  audioMocks();wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  mocks.invoke.mockImplementation(async cmd=>{if(cmd==='list_audio') return [{id:'old',blockId:'b1',voiceId:'nova',provider:'OpenAI',createdAt:'2026-10-11T12:00:00Z',durationMs:1000,current:false}];if(cmd==='render_audio') return 'take1';if(cmd==='read_audio') return new ArrayBuffer(44);});
  await wrapper.get('.render-block').trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('render_audio',{documentId:'d1',blockId:'b1',character:null,previewText:null});expect(wrapper.text()).toContain('Ältere Variante');expect(wrapper.find('audio').exists()).toBe(true);expect(HTMLMediaElement.prototype.play).toHaveBeenCalled();expect(wrapper.find('.block-info audio').exists()).toBe(true);expect(wrapper.find('.block-take-dock').exists()).toBe(true);
 });
 it('shows errors without creating a player or pretending success',async()=>{
  await start(voiced());mocks.invoke.mockRejectedValue('TTS-Key fehlt');await wrapper.get('.render-block').trigger('click');await flushPromises();
  expect(wrapper.emitted('error')!.slice(-1)[0]).toEqual(['TTS-Key fehlt']);expect(wrapper.find('audio').exists()).toBe(false);expect(wrapper.text()).not.toContain('Block vertont und gespeichert');
 });
 it('confirms an existing figure assignment while rendering without opening block configuration',async()=>{
  let data=voiced();data.blocks[0]!.reviewRequired=true;
  mocks.invoke.mockImplementation(async(cmd:string)=>{
   if(cmd==='get_block_workspace')return data;if(cmd==='get_voice_library')return {sampleText:'',voices:[],samples:[]};if(cmd==='list_audio'||cmd==='list_document_audio')return [];
   if(cmd==='edit_blocks'){data={...data,generation:1,blocks:[{...data.blocks[0]!,reviewRequired:false}]};return data;}if(cmd==='render_audio')return 'take1';if(cmd==='read_audio')return new ArrayBuffer(44);
  });
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  expect(wrapper.get('.render-block').attributes('disabled')).toBeUndefined();expect(wrapper.find('#block-character').exists()).toBe(false);
  await wrapper.get('.render-block').trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:0,operation:{kind:'confirmAssignments',blockIds:['b1']}});
  expect(mocks.invoke).toHaveBeenCalledWith('render_audio',{documentId:'d1',blockId:'b1',character:null,previewText:null});
 });
 it('exports a block take and releases its Blob URL when leaving',async()=>{
  await start(voiced());audioMocks();await wrapper.get('.render-block').trigger('click');await flushPromises();mocks.save.mockResolvedValue('/tmp/sample.wav');
  await wrapper.get('.audio-player button').trigger('click');await flushPromises();expect(mocks.invoke).toHaveBeenCalledWith('export_audio',{takeId:'take1',path:'/tmp/sample.wav'});wrapper.unmount();expect(URL.revokeObjectURL).toHaveBeenCalledWith('blob:test-audio');
 });
});

describe('Auswahl und Aufnahmeherkunft',()=>{
 it('renders the exact Unicode selection with generation guards without splitting the document',async()=>{
  audioMocks();wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  wrapper.findComponent(AnnotatedEditor).vm.$emit('selection',{from:0,to:2});await flushPromises();wrapper.findComponent(AnnotatedEditor).vm.$emit('renderSelection',{from:0,to:2});await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('render_audio',{documentId:'d1',blockId:'b1',character:null,previewText:null,selection:[0,4],expectedGeneration:0,expectedRevision:0});expect(mocks.invoke.mock.calls.some(([cmd])=>cmd==='edit_blocks')).toBe(false);expect(wrapper.text()).toContain('Auswahl vertont und gespeichert');
  expect(wrapper.find('.render-selection').exists()).toBe(false);
 });
 it('keeps historical takes accessible and supplies their original settings for hover/focus',async()=>{
  const take={id:'old',blockId:'removed-block',voiceId:'nova',provider:'OpenAI',createdAt:'2026-10-11T12:00:00Z',durationMs:1000,current:false,originalFormat:'mp3',input:{provider:'OpenAI',profileName:'Mein Studio',baseUrl:'https://example.com/v1',model:'mein-modell',voiceId:'nova',text:'Alte Aufnahme',direction:'ruhig',pace:0.9,pauseMs:500,format:'mp3'}};
  mocks.invoke.mockImplementation(async cmd=>cmd==='get_block_workspace'?voiced():cmd==='list_document_audio'?[take]:[]);wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  expect(wrapper.get('.document-audio-history').text()).toContain('Aufnahmen früherer');expect(wrapper.get('.take-details').text()).toContain('Mein Studio');expect(wrapper.get('.take-details').text()).toContain('mein-modell');expect(wrapper.get('.take-details').text()).toContain('0.9× / 500 ms');expect(wrapper.get('.audio-take').attributes('tabindex')).toBe('0');expect(wrapper.get('.take-info-trigger').attributes('aria-expanded')).toBe('false');await wrapper.get('.take-info-trigger').trigger('click');expect(wrapper.get('.take-info-trigger').attributes('aria-expanded')).toBe('true');
 });
});

it('auto-assigns explicit known speakers and marks missing prose speakers red',async()=>{
 const text='[Matt] Hallo.\nJonas sagte: Komm.';
 let data=fixture();data.blocks[0]!.text=text;data.blocks[0]!.endByte=new TextEncoder().encode(text).length;data.characters=[{id:'c1',name:'Matt',provider:'profile:test',model:'tts',voiceId:'v1',pace:1,pauseMs:0}];
 mocks.invoke.mockImplementation(async cmd=>cmd==='get_block_workspace'?data:cmd==='edit_blocks'?{...data,generation:1,blocks:[{...data.blocks[0]!,characterId:'c1'}]}:cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[]}:[]);
 wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',expect.objectContaining({operation:{kind:'autoSpeakers'}}));
 expect(wrapper.findComponent(AnnotatedEditor).props('marks')).toEqual(expect.arrayContaining([expect.objectContaining({color:'red',label:'Figur „Jonas“ in 03 Figuren & Stimmen anlegen'})]));
});

describe('Fortlaufender Blocktext',()=>{
 it('activates a marked passage in another block and sends only its exact Unicode bytes',async()=>{
  const data=voiced();data.blocks.push({...data.blocks[0]!,id:'b2',startByte:15,endByte:24,text:'😀 Ende'});audioMocks(data);
  wrapper=mount(BlockWorkspace,{attachTo:document.body,props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  const prose=wrapper.get('[data-block-id="b2"] .block-prose');const range=globalThis.document.createRange();range.setStart(prose.element.firstChild!,0);range.setEnd(prose.element.firstChild!,2);
  globalThis.window.getSelection()!.removeAllRanges();globalThis.window.getSelection()!.addRange(range);await prose.trigger('mouseup');await flushPromises();
  expect(mocks.select).toHaveBeenCalledWith(0,2,false);expect(wrapper.findComponent(AnnotatedEditor).props('documentId')).toBe('b2');
  expect(wrapper.get('[data-block-id="b1"] .block-prose').text()).toBe(data.blocks[0]!.text);
  wrapper.findComponent(AnnotatedEditor).vm.$emit('renderSelection',{from:0,to:2});await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('render_audio',{documentId:'d1',blockId:'b2',character:null,previewText:null,selection:[0,4],expectedGeneration:0,expectedRevision:0});
  globalThis.window.getSelection()!.removeAllRanges();
 });
 it('retains all block texts beyond the paginated list and rejects selection across boundaries',async()=>{
  const data=voiced();for(let i=1;i<55;i++)data.blocks.push({...data.blocks[0]!,id:`b${i+1}`,startByte:i*15,endByte:(i+1)*15,text:`Abschnitt ${i+1}`});audioMocks(data);
  wrapper=mount(BlockWorkspace,{attachTo:document.body,props:{documentId:'d1',title:'Test',settings}});await flushPromises();
  expect(wrapper.findAll('.block-stream-entry')).toHaveLength(55);expect(wrapper.get('[data-block-id="b55"] .block-prose').text()).toBe('Abschnitt 55');
  const from=wrapper.get('.block-editor').element.firstChild!,to=wrapper.get('[data-block-id="b2"] .block-prose').element.firstChild!;
  const range=globalThis.document.createRange();range.setStart(from,0);range.setEnd(to,2);globalThis.window.getSelection()!.removeAllRanges();globalThis.window.getSelection()!.addRange(range);
  await wrapper.get('[data-block-id="b2"] .block-prose').trigger('mouseup');await flushPromises();
  expect(wrapper.text()).toContain('innerhalb eines Blocks markieren');expect(wrapper.find('.render-selection').exists()).toBe(false);expect(mocks.invoke.mock.calls.some(c=>c[0]==='render_audio')).toBe(false);
  globalThis.window.getSelection()!.removeAllRanges();
 });
});

describe('Zentrale Stimmen und unabhängige Blockbesetzung',()=>{
 it('assigns only a prepared figure and shows its voice after saving',async()=>{
  const profile={id:'studio',name:'Mein Anbieter',model:'tts-1',adapter:'openai' as const,baseUrl:'https://api.openai.com/v1',voiceId:'nova',format:'wav'};
  const voice={profileId:'studio',voiceId:'nova',providerName:'Nova',name:'Erika',age:'senior',gender:'female',description:'Warme Erzählstimme'};
  let data=fixture();data.characters=[{id:'c1',name:'Erika',provider:'profile:studio',model:'tts-1',voiceId:'nova',pace:0.85,pauseMs:600}];const lib={sampleText:'Hallo',voices:[voice],samples:[]};
  mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{if(cmd==='get_voice_library')return lib;if(cmd==='get_block_workspace')return data;if(cmd==='edit_blocks'){data={...data,generation:1,blocks:[{...data.blocks[0]!,characterId:args.operation.characterId}]};return data;}return [];});
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings:{...settings,ttsProfiles:[profile]}}});await flushPromises();
  await wrapper.get('#block-character-quick').setValue('c1');await flushPromises();
  const call=mocks.invoke.mock.calls.find(([cmd])=>cmd==='edit_blocks')!;
  expect(call[1].operation).toMatchObject({kind:'configure',characterId:'c1',pace:0.85,pauseMs:600});
  expect(mocks.invoke.mock.calls.some(([cmd])=>cmd==='save_character')).toBe(false);
  expect(wrapper.find('#block-direction').exists()).toBe(false);expect(wrapper.get('.compact-block-assignment').text()).toContain('Erika · Weiblich · Großeltern');expect(wrapper.get('.block-cast').text()).toContain('Erika');
  await wrapper.get('.edit-block-assignment').trigger('click');expect(wrapper.find('#block-direction').exists()).toBe(true);expect(wrapper.text()).toContain('Warme Erzählstimme');
 });
 it('refreshes voices and probes after provider configuration closes without a project or block edit',async()=>{
  const data=voiced();data.characters[0]!.provider='profile:studio';let lib:any={sampleText:'Hallo',voices:[],samples:[]};
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='get_block_workspace'?data:cmd==='get_voice_library'?lib:[]);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();expect(wrapper.find('.listen-library-sample').exists()).toBe(false);
  lib={...lib,voices:[{profileId:'studio',voiceId:'coral',providerName:'Coral',name:'Erika',gender:'female',age:'adult',description:''}],samples:[{id:'new',profileId:'studio',voiceId:'coral',input:{model:'gpt-4o-mini-tts'}}]};
  await (wrapper.vm as unknown as {refreshVoices:()=>Promise<void>}).refreshVoices();await flushPromises();expect(wrapper.find('.listen-library-sample').exists()).toBe(true);expect(wrapper.get('.compact-block-assignment').text()).toContain('Erika · Weiblich · Erwachsen');expect(mocks.invoke.mock.calls.some(([cmd])=>cmd==='edit_blocks')).toBe(false);
 });
 it('plays a saved provider voice sample without generating or attaching project audio',async()=>{
  const data=voiced();data.characters[0]!.provider='profile:studio';
  const sample={id:'s1',profileId:'studio',voiceId:'coral',createdAt:'1',durationMs:1000,input:{model:'tts-1'},originalFormat:'wav'};
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='get_block_workspace'?data:cmd==='get_voice_library'?{sampleText:'Hallo',voices:[],samples:[sample]}:cmd==='read_voice_sample'?new ArrayBuffer(44):[]);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings}});await flushPromises();await wrapper.get('.listen-library-sample').trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('read_voice_sample',{sampleId:'s1'});expect(mocks.invoke.mock.calls.some(([cmd])=>cmd==='render_audio' || cmd==='render_voice_sample')).toBe(false);expect(wrapper.get('audio').attributes('src')).toBe('blob:test-audio');expect(wrapper.find('.audio-player button').exists()).toBe(false);
 });
});
it('keeps block notes in editing and removes sound snippets from this page',async()=>{
 const data=fixture();data.blocks[0]!.note='Regen beginnt leise';await start(data);
 expect(wrapper.get('.compact-block-assignment').text()).toContain('Block ändern');
 await wrapper.get('.edit-block-assignment').trigger('click');
 expect((wrapper.get('#block-note').element as HTMLTextAreaElement).value).toBe('Regen beginnt leise');
 expect(wrapper.find('.block-snippets').exists()).toBe(false);
 expect(mocks.invoke.mock.calls.some(([cmd])=>cmd==='list_sound_snippets')).toBe(false);
});


describe('Buchübersicht und kompakte Blockauswahl',()=>{
 it('shows the complete book map, compacts only display text, and keeps original Unicode offsets for split and audio tags',async()=>{
  const data=fixture();const text='\n\nÄpfel\n\n\n\n😀 Ende\n\n\n';data.blocks[0]!.text=text;data.blocks[0]!.endByte=new TextEncoder().encode(text).length;
  data.characters=[{id:'c1',name:'Anna',provider:'profile:eleven',model:'eleven_v3',voiceId:'voice-1',pace:1,pauseMs:0}];data.blocks[0]!.characterId='c1';
  const configured={...settings,ttsProfiles:[{id:'eleven',name:'Eleven',adapter:'elevenlabs' as const,baseUrl:'https://api.elevenlabs.io/v1',model:'eleven_v3',voiceId:'voice-1',format:'wav',tags:['<break time="1.0s" />']}]};
  mocks.invoke.mockImplementation(async cmd=>cmd==='get_block_workspace'||cmd==='edit_blocks'?data:cmd==='get_block_structure'?{kind:'chapters',entries:[{label:'Kapitel I',startByte:0,endByte:data.blocks[0]!.endByte}],warnings:[]}:cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[]}:[]);
  wrapper=mount(BlockWorkspace,{props:{documentId:'d1',title:'Test',settings:configured}});await flushPromises();
  expect(wrapper.find('.book-map').exists()).toBe(true);expect(mocks.invoke).toHaveBeenCalledWith('get_block_structure',{documentId:'d1',revision:0});
  const editor=wrapper.findComponent(AnnotatedEditor);expect(editor.props('modelValue')).toBe('Äpfel\n\n😀 Ende');
  editor.vm.$emit('splitSelection',{from:7,to:9});await flushPromises();const startByte=new TextEncoder().encode(text.slice(0,text.indexOf('😀'))).length;
  expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:0,operation:{kind:'split',blockId:'b1',startByte,endByte:startByte+4}});
  await wrapper.get('.edit-block-assignment').trigger('click');editor.vm.$emit('selection',{from:7,to:7});await flushPromises();await wrapper.get('#block-cue').setValue('<break time="1.0s" />');await wrapper.findAll('.block-cues button').find(b=>b.text()==='Tag am Cursor setzen')!.trigger('click');
  expect(wrapper.findComponent(AnnotatedEditor).props('marks')[0].from).toBe(7);expect(data.blocks[0]!.text).toBe(text);
  expect(wrapper.findAll('.panel-resizer').length).toBe(1);
 });
});
