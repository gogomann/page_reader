import {describe,it,expect,vi} from 'vitest';
import {mount,flushPromises} from '@vue/test-utils';
import CharacterWorkspace from './CharacterWorkspace.vue';
const mocks=vi.hoisted(()=>({invoke:vi.fn()}));vi.mock('@tauri-apps/api/core',()=>({invoke:mocks.invoke}));
describe('Figuren und vorbereitete Voices',()=>{
 it('explains why a new figure cannot yet be saved and enables saving after a name is entered',async()=>{
  const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[]};
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[],presets:[]}:[]);
  const wrapper=mount(CharacterWorkspace,{props:{documentId:'d1',settings}});await flushPromises();
  await wrapper.findAll('.character-list button')[0]!.trigger('click');
  expect(wrapper.get('.figure-actions').text()).toContain('Bitte gib einen Namen für die Figur ein.');
  expect(wrapper.get('.figure-actions .primary').attributes('disabled')).toBeDefined();
  await wrapper.get('#figure-name').setValue('Anna');
  expect(wrapper.get('.figure-actions .primary').attributes('disabled')).toBeUndefined();
  expect(wrapper.get('.figure-actions').text()).not.toContain('Bitte gib einen Namen');wrapper.unmount();
 });
 it('assigns a prepared Libra voice to an existing figure and saves it',async()=>{
  const profile={id:'libra',name:'Libra',adapter:'openai' as const,baseUrl:'http://127.0.0.1:8880/v1',model:'tts-1',voiceId:'sofia',format:'wav'};
  const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[profile]};
  const figure={id:'figure',name:'Erzählerin',provider:'',model:'',voiceId:'',direction:'',pace:1,pauseMs:0};
  const preset={id:'preset',profileId:'libra',voiceId:'sofia',name:'Sofia',gender:'female',age:'adult',instruction:'warm'};
  mocks.invoke.mockImplementation(async(cmd:string,args:any)=>cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[],presets:[preset]}:cmd==='get_project_characters'?[figure]:cmd==='save_project_character'?[args.character]:undefined);
  const wrapper=mount(CharacterWorkspace,{props:{documentId:'d1',settings}});await flushPromises();
  await wrapper.findAll('.character-list button')[1]!.trigger('click');await wrapper.get('#figure-voice').setValue('preset');
  expect(wrapper.text()).not.toContain('Dieses Modell unterstützt in der aktuellen TTS-Anbindung keine freie Regieanweisung.');
  await wrapper.get('form').trigger('submit');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('save_project_character',{documentId:'d1',character:expect.objectContaining({id:'figure',name:'Erzählerin',provider:'profile:libra',model:'tts-1',voiceId:'sofia',voicePresetId:'preset',direction:'warm'})});
  expect(wrapper.text()).toContain('Figur gespeichert.');wrapper.unmount();
 });
 it('keeps an archived provider voice readable on an existing figure',async()=>{
  const profile={id:'old',name:'Ehemaliger Anbieter',adapter:'openai' as const,baseUrl:'https://api.openai.com/v1',model:'gpt-4o-mini-tts',voiceId:'coral',format:'wav'};
  const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[],archivedTtsProfiles:[profile]};
  const workspace={generation:0,revision:0,currentRevision:0,stale:false,canUndo:false,canRedo:false,blocks:[],characters:[{id:'c1',name:'Diana',provider:'profile:old',model:'gpt-4o-mini-tts',voiceId:'coral',direction:'Leise',voicePresetId:'preset-1'}]};
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[],presets:[{id:'preset-1',profileId:'old',voiceId:'coral',name:'Diana Oma',gender:'female',age:'90 Jahre',instruction:'Leise'}]}:cmd==='get_project_characters'?workspace.characters:cmd==='get_block_workspace'?Promise.reject('Blockgrenzen sind beschädigt'):undefined);
  const wrapper=mount(CharacterWorkspace,{props:{documentId:'d1',settings}});await flushPromises();expect(wrapper.get('.character-list').text()).toContain('Diana Oma');await wrapper.findAll('.character-list button')[1]!.trigger('click');expect(wrapper.get('#figure-voice').text()).toContain('Diana Oma · archiviert');expect((wrapper.get('#figure-direction').element as HTMLTextAreaElement).value).toBe('Leise');wrapper.unmount();
 });
 it('copies a prepared voice instruction into a book-specific figure and permits the same source voice in two variants',async()=>{
  const profile={id:'studio',name:'Technischer Anbieter',adapter:'openai' as const,baseUrl:'https://api.openai.com/v1',model:'gpt-4o-mini-tts',voiceId:'coral',format:'wav',tags:['[laughs]','<break time="1.0s" />']};
  const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[profile]};
  const workspace={generation:0,revision:0,currentRevision:0,stale:false,canUndo:false,canRedo:false,blocks:[],characters:[]};
  const presets=[{id:'young',profileId:'studio',voiceId:'coral',name:'Diana jung',gender:'female',age:'22 Jahre',instruction:'Jung und gesund sprechen'},{id:'old',profileId:'studio',voiceId:'coral',name:'Diana Oma',gender:'female',age:'90 Jahre',instruction:'Alt und krank sprechen'}];
  mocks.invoke.mockImplementation(async(cmd:string,args:any)=>cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[],presets}:cmd==='save_project_character'?[{...args.character,id:'c1'}]:cmd==='get_project_characters'?workspace.characters:cmd==='get_block_workspace'?Promise.reject('Blockgrenzen sind beschädigt'):undefined);
  const wrapper=mount(CharacterWorkspace,{props:{documentId:'d1',settings}});await flushPromises();await wrapper.findAll('.character-list button')[0]!.trigger('click');
  expect(wrapper.get('#figure-voice').text()).toContain('Diana jung');expect(wrapper.get('#figure-voice').text()).toContain('Diana Oma');expect(wrapper.get('#figure-voice').text()).not.toContain('Technischer Anbieter');
  await wrapper.get('#figure-name').setValue('Diana');await wrapper.get('#figure-voice').setValue('old');expect((wrapper.get('#figure-direction').element as HTMLTextAreaElement).value).toBe('Alt und krank sprechen');
  await wrapper.get('#figure-direction').setValue('Alt, krank und heiser sprechen');await wrapper.get('#figure-pace').setValue('0.85');await wrapper.get('#figure-pause').setValue('600');await wrapper.get('form').trigger('submit');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('save_project_character',{documentId:'d1',character:expect.objectContaining({provider:'profile:studio',model:'gpt-4o-mini-tts',voiceId:'coral',direction:'Alt, krank und heiser sprechen',pace:0.85,pauseMs:600})});
  expect(wrapper.text()).not.toContain('[laughs]');expect(wrapper.text()).toContain('<break time="1.0s" />');wrapper.unmount();
 });
 it('opens an existing figure and saves name changes without a prepared voice',async()=>{
  const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[]};
  let workspace={generation:0,revision:0,currentRevision:0,stale:false,canUndo:false,canRedo:false,blocks:[],characters:[{id:'c1',name:'Erzählerin',provider:'',model:'',voiceId:'',direction:'',voicePresetId:null}]};
  mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{if(cmd==='get_voice_library')throw new Error('Bibliothek nicht erreichbar');if(cmd==='save_project_character'){workspace={...workspace,characters:[args.character]};return workspace.characters;}if(cmd==='get_project_characters')return workspace.characters;if(cmd==='get_block_workspace')throw new Error('Blockgrenzen sind beschädigt');});
  const wrapper=mount(CharacterWorkspace,{props:{documentId:'d1',settings}});await flushPromises();
  expect(wrapper.get('.character-empty').text()).toContain('Wähle eine Figur');expect(wrapper.get('.character-error').text()).toContain('nicht geladen');
  await wrapper.findAll('.character-list button')[1]!.trigger('click');expect((wrapper.get('#figure-name').element as HTMLInputElement).value).toBe('Erzählerin');
  await wrapper.get('#figure-name').setValue('Neue Erzählerin');expect(wrapper.get('.figure-actions .primary').attributes('disabled')).toBeUndefined();
  await wrapper.get('form').trigger('submit');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('save_project_character',{documentId:'d1',character:expect.objectContaining({name:'Neue Erzählerin',voiceId:''})});expect(wrapper.text()).toContain('Figur gespeichert.');wrapper.unmount();
 });
 it('keeps the edit form open and shows a save error beside the figure',async()=>{
  const settings={providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[]};
  const workspace={generation:0,revision:0,currentRevision:0,stale:false,canUndo:false,canRedo:false,blocks:[],characters:[{id:'c1',name:'Anna',provider:'',model:'',voiceId:'',direction:''}]};
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='get_voice_library'?{sampleText:'',voices:[],samples:[],presets:[]}:cmd==='save_project_character'?Promise.reject('Schreibfehler'):cmd==='get_project_characters'?workspace.characters:cmd==='get_block_workspace'?Promise.reject('Blockgrenzen sind beschädigt'):undefined);
  const wrapper=mount(CharacterWorkspace,{props:{documentId:'d1',settings}});await flushPromises();await wrapper.findAll('.character-list button')[1]!.trigger('click');await wrapper.get('#figure-name').setValue('Anna geändert');await wrapper.get('form').trigger('submit');await flushPromises();
  expect(wrapper.get('.character-error').text()).toContain('Schreibfehler');expect((wrapper.get('#figure-name').element as HTMLInputElement).value).toBe('Anna geändert');wrapper.unmount();
 });
});
