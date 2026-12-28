import { mount, flushPromises } from '@vue/test-utils';
import { describe, it, expect, vi, beforeEach } from 'vitest';
import SettingsDialog from './SettingsDialog.vue';
const mock = vi.hoisted(() => ({ invoke: vi.fn(), open: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: mock.invoke }));
vi.mock('@tauri-apps/plugin-opener', () => ({ openUrl: mock.open }));
const settings = () => ({ providerName: 'Custom', baseUrl: '', model: '', fontSize: 19, lineHeight: 1.9, hasApiKey: false });
beforeEach(() => { vi.clearAllMocks(); mock.invoke.mockResolvedValue(false); });
describe('Einstellungstabs und Anbietervorgaben', () => {
  it('opens the settings page and switches all five vertical tabs with the keyboard', async () => {
    const wrapper = mount(SettingsDialog, { props: { settings: settings() } });
    expect(wrapper.findAll('[role=tab]').map(tab => tab.text())).toEqual(['Übersicht', 'LLM', 'Themes', 'TTS', 'Voice']);
    expect(wrapper.get('#panel-overview').isVisible()).toBe(true);
    expect(wrapper.get('main.settings-page').attributes('aria-label')).toBe('Einstellungen');
    await wrapper.get('#tab-overview').trigger('keydown', { key: 'ArrowDown' });
    expect(wrapper.get('#panel-llm').isVisible()).toBe(true);
    await wrapper.get('#tab-llm').trigger('keydown', { key: 'End' }); expect(wrapper.get('#panel-voice').isVisible()).toBe(true);
    await wrapper.get('#tab-voice').trigger('keydown', { key: 'Home' }); expect(wrapper.get('#panel-overview').isVisible()).toBe(true);wrapper.unmount();
  });
  it('fills provider URLs, clears stale models, and does not make a network test automatically', async () => {
    const wrapper = mount(SettingsDialog, { props: { settings: settings() } });
    await wrapper.get('#tab-llm').trigger('click'); await wrapper.get('#llm-provider').setValue('google'); await flushPromises();
    expect((wrapper.get('#base-url').element as HTMLInputElement).value).toBe('https://generativelanguage.googleapis.com/v1beta/openai');
    expect((wrapper.get('#model-id').element as HTMLInputElement).value).toBe('gemini-3.8-flash');
    await wrapper.get('#llm-provider').setValue('groq'); await flushPromises();
    expect((wrapper.get('#base-url').element as HTMLInputElement).value).toBe('https://api.groq.com/openai/v1');
    expect((wrapper.get('#model-id').element as HTMLInputElement).value).toBe('');
    expect(mock.invoke.mock.calls.every(call => ['key_status','get_voice_library','import_legacy_voice_presets'].includes(call[0]))).toBe(true);wrapper.unmount();
  });
  it('preserves key input between tabs and prevents sending it to another provider', async () => {
    const wrapper = mount(SettingsDialog, { props: { settings: settings() } });
    await wrapper.get('#tab-llm').trigger('click'); await wrapper.get('#api-key').setValue('test-only-key');
    expect(wrapper.get('#llm-provider').attributes('disabled')).toBeDefined();
    await wrapper.get('#tab-themes').trigger('click'); await wrapper.get('#tab-llm').trigger('click');
    expect((wrapper.get('#api-key').element as HTMLInputElement).value).toBe('test-only-key');wrapper.unmount();
  });
  it('persists independent TTS profiles without mixing their keys into LLM settings', async () => {
    const wrapper=mount(SettingsDialog,{props:{settings:settings()}});
    await wrapper.get('#tab-tts').trigger('click');await wrapper.get('.profile-list button').trigger('click');
    await wrapper.get('#profile-adapter').setValue('elevenlabs');expect((wrapper.get('#profile-model').element as HTMLInputElement).value).toBe('eleven_multilingual_v2');
    await wrapper.get('#profile-key').setValue('test-tts-key');await wrapper.get('#profile-voice').setValue('voice-example');
    mock.invoke.mockImplementation(async(cmd,args)=>cmd==='save_tts_profile'?{...settings(),ttsProfiles:[{...args.profile,hasKey:true}]}:cmd==='save_settings'?{...args.settings,hasApiKey:false}:false);
    await wrapper.get('#tab-themes').trigger('click');await wrapper.findAll('.theme-options button')[2]!.trigger('click');
    await wrapper.get('form').trigger('submit');await flushPromises();
    expect(mock.invoke).toHaveBeenCalledWith('save_tts_profile',expect.objectContaining({apiKey:'test-tts-key',profile:expect.objectContaining({adapter:'elevenlabs',voiceId:'voice-example'})}));
    expect(mock.invoke).toHaveBeenLastCalledWith('save_settings',expect.objectContaining({apiKey:null,ttsApiKey:null,settings:expect.objectContaining({theme:'dark',ttsProfiles:expect.arrayContaining([expect.objectContaining({voiceId:'voice-example'})])})}));
    wrapper.unmount();
  });
  it('opens API-key help in the external browser only on click', async () => {
    const wrapper = mount(SettingsDialog, { props: { settings: settings() } });
    await wrapper.get('#tab-llm').trigger('click'); await wrapper.get('#llm-provider').setValue('openai'); await flushPromises();
    expect(mock.open).not.toHaveBeenCalled(); await wrapper.get('#panel-llm .preset-help a').trigger('click');
    expect(mock.open).toHaveBeenCalledWith('https://platform.openai.com/api-keys');wrapper.unmount();
  });
});

describe('Eigene Theme-Farben',()=>{
  it('saves a valid theme change automatically without a final save button',async()=>{
    vi.useFakeTimers();
    mock.invoke.mockImplementation(async(cmd,args)=>cmd==='save_settings'?{...args.settings,hasApiKey:false}:false);
    const wrapper=mount(SettingsDialog,{props:{settings:settings()}});
    try{
      await wrapper.get('#tab-themes').trigger('click');
      await wrapper.get('#color-accent').setValue('#713bb8');
      expect(wrapper.find('.settings-footer button').exists()).toBe(false);
      await vi.advanceTimersByTimeAsync(850);await flushPromises();
      expect(mock.invoke).toHaveBeenCalledWith('save_settings',expect.objectContaining({settings:expect.objectContaining({themeColors:expect.objectContaining({paper:expect.objectContaining({accent:'#713bb8'})})})}));
    }finally{wrapper.unmount();vi.useRealTimers();}
  });
  it('retains independent palettes, previews buttons and saves the selected colors',async()=>{
    const initial={...settings(),themeColors:{paper:{accent:'#123456'}}};
    mock.invoke.mockImplementation(async(cmd,args)=>cmd==='save_settings'?{...args.settings,hasApiKey:false}:false);
    const wrapper=mount(SettingsDialog,{props:{settings:initial}});await wrapper.get('#tab-themes').trigger('click');
    await wrapper.get('#color-accent').setValue('#713bb8');await wrapper.get('#color-button').setValue('#d7cbea');
    expect(initial.themeColors.paper.accent).toBe('#123456');
    expect(wrapper.get('.theme-preview-buttons').text()).toContain('Hauptbutton');
    await wrapper.findAll('.theme-options button')[2]!.trigger('click');await wrapper.get('#color-accent').setValue('#f4b860');
    await wrapper.get('.reset-theme-colors').trigger('click');expect((wrapper.get('#color-accent').element as HTMLInputElement).value).toBe('#a5c791');
    await wrapper.findAll('.theme-options button')[0]!.trigger('click');expect((wrapper.get('#color-accent').element as HTMLInputElement).value).toBe('#713bb8');
    await wrapper.get('form').trigger('submit');await flushPromises();expect(mock.invoke).toHaveBeenCalledWith('save_settings',expect.objectContaining({settings:expect.objectContaining({themeColors:{paper:{accent:'#713bb8',button:'#d7cbea'}}})}));wrapper.unmount();
  });
  it('rejects invalid color text without sending settings or changing to unsafe CSS',async()=>{
    const wrapper=mount(SettingsDialog,{props:{settings:settings()}});await wrapper.get('#tab-themes').trigger('click');
    await wrapper.get('[aria-label="Hauptbutton · Hintergrund · Hex-Farbe"]').setValue('invalid');
    expect(wrapper.find('.settings-footer button').exists()).toBe(false);
    expect(wrapper.get('.settings-page').attributes('style')).toContain('--accent: #375e4b');
    await wrapper.get('form').trigger('submit');await flushPromises();expect(mock.invoke).not.toHaveBeenCalledWith('save_settings',expect.anything());wrapper.unmount();
  });
});

describe('Wiederholbare Einstellungen',()=>{
  it('does not restore a deleted legacy TTS provider on the next settings save',async()=>{
    const legacy={id:'legacy-tts',name:'OpenRouter',adapter:'openrouter' as const,baseUrl:'https://openrouter.ai/api/v1',model:'test/speech',voiceId:'test',format:'mp3'};
    const initial={...settings(),tts:{providerName:'OpenRouter',baseUrl:legacy.baseUrl,model:legacy.model,voiceId:legacy.voiceId},ttsProfiles:[legacy]};
    const confirm=vi.spyOn(window,'confirm').mockReturnValue(true);
    mock.invoke.mockImplementation(async(cmd,args)=>cmd==='delete_tts_profile'?{...initial,tts:{providerName:'',baseUrl:'',model:'',voiceId:''},ttsProfiles:[]}:cmd==='save_settings'?{...args.settings,hasApiKey:false}:false);
    const wrapper=mount(SettingsDialog,{props:{settings:initial}});await wrapper.get('#tab-tts').trigger('click');await flushPromises();
    await wrapper.findAll('button').find(b=>b.text()==='Provider löschen')!.trigger('click');await flushPromises();
    await wrapper.get('form').trigger('submit');await flushPromises();
    expect(mock.invoke).toHaveBeenCalledWith('save_settings',expect.objectContaining({settings:expect.objectContaining({tts:{providerName:'',baseUrl:'',model:'',voiceId:''},ttsProfiles:[]})}));
    confirm.mockRestore();wrapper.unmount();
  });
  it('deletes a saved LLM profile through the backend',async()=>{
    const initial={...settings(),providerName:'Erster',baseUrl:'https://api.openai.com/v1',model:'one',llmProfiles:[{id:'one',name:'Erster',baseUrl:'https://api.openai.com/v1',model:'one'}],activeLlmProfileId:'one'};
    const confirm=vi.spyOn(window,'confirm').mockReturnValue(true);
    mock.invoke.mockImplementation(async(cmd,args)=>cmd==='save_settings'?{...args.settings,hasApiKey:false}:cmd==='remove_llm_profile'?{...initial,llmProfiles:[],activeLlmProfileId:'',baseUrl:'',model:''}:false);
    const wrapper=mount(SettingsDialog,{props:{settings:initial}});
    await wrapper.get('#tab-llm').trigger('click');await wrapper.get('.delete-provider').trigger('click');await flushPromises();
    expect(mock.invoke).toHaveBeenCalledWith('remove_llm_profile',{profileId:'one'});
    expect(wrapper.findAll('.llm-profile-list button').length).toBe(1);
    confirm.mockRestore();wrapper.unmount();
  });
  it('keeps independent LLM profiles in the left list and saves the active profile',async()=>{
    const initial={...settings(),providerName:'Lokal',baseUrl:'http://localhost:1234/v1',model:'erstes'};
    mock.invoke.mockImplementation(async(cmd,args)=>cmd==='save_settings'?{...args.settings,hasApiKey:false}:false);
    const wrapper=mount(SettingsDialog,{props:{settings:initial}});
    await wrapper.get('#tab-llm').trigger('click');
    await wrapper.get('.llm-profile-list button:last-child').trigger('click');
    await wrapper.get('#provider-name').setValue('Zweiter Anbieter');
    await wrapper.get('#model-id').setValue('zweites');
    expect(wrapper.findAll('.llm-profile-list button').length).toBe(3);
    await wrapper.get('form').trigger('submit');await flushPromises();
    expect(mock.invoke).toHaveBeenCalledWith('save_settings',expect.objectContaining({settings:expect.objectContaining({activeLlmProfileId:expect.any(String),llmProfiles:expect.arrayContaining([expect.objectContaining({name:'Lokal',model:'erstes'}),expect.objectContaining({name:'Zweiter Anbieter',model:'zweites'})])})}));
    wrapper.unmount();
  });
  it('creates a named theme version and previews all variants',async()=>{
    mock.invoke.mockImplementation(async(cmd,args)=>cmd==='save_settings'?{...args.settings,hasApiKey:false}:false);
    const wrapper=mount(SettingsDialog,{props:{settings:settings()}});
    await wrapper.get('#tab-themes').trigger('click');
    await wrapper.get('.add-theme').trigger('click');
    await wrapper.get('#theme-version-name').setValue('Mein Hörbuch');
    expect(wrapper.findAll('.theme-tile-preview').length).toBe(4);
    expect(wrapper.get('.theme-options').text()).toContain('Mein Hörbuch');
    await wrapper.get('form').trigger('submit');await flushPromises();
    expect(mock.invoke).toHaveBeenCalledWith('save_settings',expect.objectContaining({settings:expect.objectContaining({themeVersions:expect.arrayContaining([expect.objectContaining({name:'Mein Hörbuch',baseTheme:'paper'})])})}));
    wrapper.unmount();
  });
});
