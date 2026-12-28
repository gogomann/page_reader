import {mount,flushPromises} from '@vue/test-utils';
import {describe,it,expect,vi,beforeEach} from 'vitest';
import TtsProfiles from './TtsProfiles.vue';
import type {Settings,TtsProfile} from './types';
const mocks=vi.hoisted(()=>({invoke:vi.fn()}));vi.mock('@tauri-apps/api/core',()=>({invoke:mocks.invoke}));
const profile=(id:string):TtsProfile=>({id,name:`Studio ${id}`,adapter:'openai',baseUrl:'https://api.openai.com/v1',model:'gpt-4o-mini-tts',voiceId:'coral',format:'wav',hasKey:true});
const settings=():Settings=>({providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[profile('one'),profile('two')]});
beforeEach(()=>vi.clearAllMocks());
describe('TTS-Provider getrennt von Voices',()=>{
 it('saves pasted Libra tags individually, including tags containing spaces',async()=>{
  const wrapper=mount(TtsProfiles,{props:{settings:settings()}});await flushPromises();
  await wrapper.get('#profile-tags').setValue('<laugh> <chuckle> <giggle>\n<heavy breath> <short pause> <long pause>');
  mocks.invoke.mockImplementation(async(cmd:string,args:{profile:TtsProfile})=>cmd==='save_tts_profile'?{...settings(),ttsProfiles:[args.profile,profile('two')]}:null);
  await (wrapper.vm as unknown as {flush:()=>Promise<void>}).flush();
  expect(mocks.invoke).toHaveBeenCalledWith('save_tts_profile',expect.objectContaining({profile:expect.objectContaining({tags:['<laugh>','<chuckle>','<giggle>','<heavy breath>','<short pause>','<long pause>']})}));wrapper.unmount();
 });
 it('archives a provider without deleting its configuration',async()=>{
  const confirm=vi.spyOn(window,'confirm').mockReturnValue(true);
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='remove_tts_profile'?{...settings(),ttsProfiles:[profile('two')],archivedTtsProfiles:[profile('one')]}:null);
  const wrapper=mount(TtsProfiles,{props:{settings:settings()}});await flushPromises();
  await wrapper.findAll('button').find(b=>b.text()==='Provider archivieren')!.trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('remove_tts_profile',{profileId:'one'});
  expect(wrapper.emitted('updated')?.[0]?.[0]).toEqual(expect.objectContaining({archivedTtsProfiles:[expect.objectContaining({id:'one',voiceId:'coral'})]}));
  confirm.mockRestore();wrapper.unmount();
 });
 it('reveals a locally stored key on demand and keeps a draft key scoped to its profile',async()=>{
  mocks.invoke.mockResolvedValue('local-test-key');const wrapper=mount(TtsProfiles,{props:{settings:settings()}});await flushPromises();
  expect(mocks.invoke).not.toHaveBeenCalled();await wrapper.findAll('button').find(b=>b.text()==='Key anzeigen')!.trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('reveal_tts_profile_key',{profileId:'one'});expect((wrapper.get('[aria-label="Gespeicherter API-Key"]').element as HTMLInputElement).value).toBe('local-test-key');
  await wrapper.get('#profile-key').setValue('new-key');expect(wrapper.findAll('.profile-list button').every(b=>b.attributes('disabled')!==undefined)).toBe(true);wrapper.unmount();
 });
 it('tests the connection near the key and loads model and voice dropdowns',async()=>{
  const wrapper=mount(TtsProfiles,{props:{settings:settings()}});await wrapper.findAll('.profile-list button')[1]!.trigger('click');
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='test_tts_profile'?{models:[{id:'model',name:'Mein Modell'}],voices:[{id:'voice',name:'Meine Stimme'}],modelError:null,voiceError:null}:null);
  await wrapper.findAll('button').find(b=>b.text()==='Verbindung prüfen und Modelle/Stimmen laden')!.trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('test_tts_profile',expect.objectContaining({profile:expect.objectContaining({id:'two'}),apiKey:null}));expect(mocks.invoke).not.toHaveBeenCalledWith('save_tts_profile',expect.anything());
  expect(wrapper.get('.connection-check .success-message').text()).toContain('Katalog geladen');expect(wrapper.get('#profile-model').text()).toContain('Mein Modell');expect(wrapper.get('#profile-voice').text()).toContain('Meine Stimme');wrapper.unmount();
 });
 it('shows a local red diagnostic when connection verification fails',async()=>{
  mocks.invoke.mockRejectedValue('401 · API-Key ungültig');const wrapper=mount(TtsProfiles,{props:{settings:settings()}});await flushPromises();await wrapper.findAll('button').find(b=>b.text()==='Verbindung prüfen und Modelle/Stimmen laden')!.trigger('click');await flushPromises();
  expect(wrapper.get('.connection-check .failure-message').text()).toContain('API-Key ungültig');wrapper.unmount();
 });
 it('offers OpenRouter and changes the voice list with the selected model',async()=>{
  const wrapper=mount(TtsProfiles,{props:{settings:settings()}});await flushPromises();
  await wrapper.get('#profile-adapter').setValue('openrouter');
  expect((wrapper.get('#profile-url').element as HTMLInputElement).value).toBe('https://openrouter.ai/api/v1');
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='test_tts_profile'?{models:[{id:'z/speech',name:'Z Speech',supportedVoices:['Zoe']},{id:'a/speech',name:'A Speech',supportedVoices:['Ada']}],voices:[],modelError:null,voiceError:null}:null);
  await wrapper.findAll('button').find(b=>b.text()==='Verbindung prüfen und Modelle/Stimmen laden')!.trigger('click');await flushPromises();
  await wrapper.get('#profile-model').setValue('a/speech');
  expect(wrapper.get('#profile-voice').text()).toContain('Ada');
  expect(wrapper.get('#profile-voice').text()).not.toContain('Zoe');
  wrapper.unmount();
 });
 it('can permanently delete a saved provider and retains the other profile',async()=>{
  const confirm=vi.spyOn(window,'confirm').mockReturnValue(true);
  mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='delete_tts_profile'?{...settings(),ttsProfiles:[profile('two')]}:null);
  const wrapper=mount(TtsProfiles,{props:{settings:settings()}});await flushPromises();
  await wrapper.findAll('button').find(b=>b.text()==='Provider löschen')!.trigger('click');await flushPromises();
  expect(mocks.invoke).toHaveBeenCalledWith('delete_tts_profile',{profileId:'one'});
  expect(wrapper.emitted('updated')?.[0]?.[0]).toEqual(expect.objectContaining({ttsProfiles:[expect.objectContaining({id:'two'})]}));
  confirm.mockRestore();wrapper.unmount();
 });
});
