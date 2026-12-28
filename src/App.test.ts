import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushPromises, mount, type VueWrapper } from '@vue/test-utils';
import App from './App.vue';
import AnnotatedEditor from './AnnotatedEditor.vue';
vi.mock('./AnnotatedEditor.vue', () => ({ default: { name:'AnnotatedEditor', props:['modelValue','marks','disabled','documentId'], methods:{select:(...args:unknown[])=>mocks.select(...args),selectionRange:()=>mocks.selectionRange}, emits:['input','selection','mark','check','error'], template:`<textarea aria-label="Lesefassung bearbeiten" :value="modelValue" :disabled="disabled" @input="$emit('input',$event.target.value)" />` } }));
import type { Project } from './types';
const mocks = vi.hoisted(() => ({ invoke: vi.fn(), open: vi.fn(), save:vi.fn(), close: vi.fn(), destroy: vi.fn(), select:vi.fn(), selectionRange:{from:0,to:0} }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke, isTauri: () => true }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: mocks.open, save:mocks.save }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ onCloseRequested: mocks.close, destroy: mocks.destroy }) }));
const fixture = (): Project => ({ id: 'p1', name: 'Testbuch', path: '/test/book', documents: [
  { id: 'd1', title: 'Kapitel eins', workingText: 'Original', originalText: 'Original', revision: 0, sourcePath: 'sources/1.txt', sourceKind:'paste' },
  { id: 'd2', title: 'Kapitel zwei', workingText: 'Zweites Kapitel', originalText: 'Zweites Kapitel', revision: 0, sourcePath: 'sources/2.txt', sourceKind:'paste' },
] });
let wrapper: VueWrapper;
async function start() { wrapper = mount(App); await flushPromises(); return wrapper; }
beforeEach(() => {
  vi.useFakeTimers(); vi.clearAllMocks(); mocks.open.mockReset(); mocks.save.mockReset();
  mocks.selectionRange={from:0,to:0};
  mocks.close.mockResolvedValue(() => {});
  mocks.invoke.mockImplementation(async (command: string, args: {text?:string} = {}) => command === 'get_cursor' ? null : command === 'get_history_status' ? {canUndo:false,canRedo:false,undoCount:0,redoCount:0} : command === 'save_document' ? args.text === 'Original' ? 0 : 1 : command === 'restore_project' ? fixture() : ['list_suggestions','list_changes','list_projects'].includes(command) ? [] : command === 'get_settings' ? { providerName: 'Test', baseUrl: '', model: '', fontSize: 19, lineHeight: 1.9, hasApiKey: false } : 1);
});
afterEach(() => { wrapper?.unmount(); vi.useRealTimers(); });
describe('Autosave und Projektwechsel', () => {
  it('restores a document and edits only the working copy', async () => {
    await start(); await wrapper.get('[aria-label="Lesefassung bearbeiten"]').setValue('Bearbeitet');
    await vi.advanceTimersByTimeAsync(650); await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_document', { documentId: 'd1', expectedRevision: 0, text: 'Bearbeitet' });
    const button = wrapper.findAll('button').find(b => b.text().includes('Original vergleichen'))!;
    await button.trigger('click'); expect(wrapper.get('pre').text()).toBe('Original'); expect(wrapper.text()).toContain('Revision 1');
  });
  it('saves typing that arrives while an earlier save is in flight', async () => {
    await start(); let resolve!: (n: number) => void;
    mocks.invoke.mockImplementation((cmd: string) => cmd === 'save_document' ? new Promise<number>(r => { resolve = r; }) : cmd === 'list_changes' ? [] : fixture());
    await wrapper.get('textarea').setValue('Erster Stand'); await vi.advanceTimersByTimeAsync(650);
    await wrapper.get('textarea').setValue('Neuester Stand'); resolve(1); await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_document', { documentId: 'd1', expectedRevision: 1, text: 'Neuester Stand' });
    resolve(2); await flushPromises(); expect(wrapper.text()).toContain('Revision 2'); expect(wrapper.text()).toContain('Lokal gespeichert');
  });
  it('drains typing that arrives while save metadata is still loading',async()=>{
    await start();let completeMetadata!:()=>void;let delay=true;
    mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='save_document'?1:cmd==='list_changes' && delay ? new Promise<unknown[]>(resolve=>{completeMetadata=()=>{delay=false;resolve([]);};}):cmd==='get_history_status'?{canUndo:true,canRedo:false,undoCount:1,redoCount:0}:[]);
    await wrapper.get('textarea').setValue('Erster Stand');await vi.advanceTimersByTimeAsync(650);
    await wrapper.get('textarea').setValue('Neuester Stand');await vi.advanceTimersByTimeAsync(650);
    completeMetadata();await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_document',{documentId:'d1',expectedRevision:1,text:'Neuester Stand'});
    expect(wrapper.text()).toContain('Lokal gespeichert');
  });
  it('preserves unsaved text and prevents switching when saving fails', async () => {
    await start(); mocks.invoke.mockRejectedValue(new Error('Datenträger voll'));
    await wrapper.get('textarea').setValue('Nicht verlieren'); await wrapper.findAll('.document-link')[1]!.trigger('click'); await flushPromises();
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Nicht verlieren');
    expect(wrapper.find('[role="alertdialog"]').exists()).toBe(true); expect(wrapper.text()).toContain('Datenträger voll');
  });
  it('flushes a pending change before closing', async () => {
    await start(); await wrapper.get('textarea').setValue('Letzte Änderung');
    const preventDefault = vi.fn(); await mocks.close.mock.calls[0]![0]({ preventDefault });
    expect(preventDefault).toHaveBeenCalled(); expect(mocks.invoke).toHaveBeenCalledWith('save_document', { documentId: 'd1', expectedRevision: 0, text: 'Letzte Änderung' });
    expect(mocks.destroy).toHaveBeenCalled();
  });
  it('does not close the window when the final save fails', async () => {
    await start(); mocks.invoke.mockRejectedValue('Speicherfehler'); await wrapper.get('textarea').setValue('Behalten');
    await mocks.close.mock.calls[0]![0]({ preventDefault: vi.fn() }); expect(mocks.destroy).not.toHaveBeenCalled();
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Behalten');
  });
  it('registers close protection even if restoring the previous project fails', async () => {
    mocks.invoke.mockRejectedValue('Projekt nicht gefunden'); await start();
    expect(mocks.close).toHaveBeenCalledOnce(); expect(wrapper.text()).toContain('Projekt nicht gefunden');
  });
});

describe('Konfiguration und nächster Arbeitsschritt', () => {
  it('makes spelling discoverable and shows setup when no provider is configured', async () => {
    await start();
    await wrapper.get('.next-step button').trigger('click'); await flushPromises();
    expect(wrapper.get('.suggestions-panel').text()).toContain('KI-Anbieter einrichten');
    expect(wrapper.findAll('textarea').length).toBe(1);
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Original');
    await wrapper.get('.suggestions-panel .primary').trigger('click'); await flushPromises();
    expect(wrapper.find('[aria-label="Einstellungen"]').exists()).toBe(true);
    expect(wrapper.get('.settings-page').isVisible()).toBe(true);
    expect(wrapper.get('.main-tabs').isVisible()).toBe(false);
    expect(wrapper.find('#base-url').exists()).toBe(true); expect(wrapper.get('#api-key').attributes('type')).toBe('password');
  });
  it('never starts a provider request merely by opening the next workspace', async () => {
    await start(); await wrapper.get('.next-step button').trigger('click'); await flushPromises();
    expect(mocks.invoke.mock.calls.some(call => call[0] === 'check_spelling')).toBe(false);
  });
  it('persists settings and applies reading preferences without changing document text', async () => {
    await start(); await wrapper.get('.config-button').trigger('click'); await flushPromises();
    await wrapper.get('#font-size').setValue('24');
    const settings = { providerName: 'Test', baseUrl: 'http://localhost:1234/v1', model: 'local-model', fontSize: 24, lineHeight: 1.9, hasApiKey: true };
    await wrapper.get('#base-url').setValue(settings.baseUrl); await wrapper.get('#model-id').setValue(settings.model); await wrapper.get('#api-key').setValue('test-only-key');
    mocks.invoke.mockImplementation(async (cmd: string) => cmd === 'save_settings' ? settings : []);
    await wrapper.get('.settings-dialog form').trigger('submit'); await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_settings', expect.objectContaining({ settings: expect.objectContaining({ providerName: 'Test', baseUrl: settings.baseUrl, model: settings.model, fontSize: 24, theme: 'paper' }), apiKey: 'test-only-key', removeKey: false, ttsApiKey: null, removeTtsKey: false }));
    expect(wrapper.find('.settings-dialog').exists()).toBe(true);await wrapper.get('[aria-label="Zur Werkstatt zurück"]').trigger('click');await flushPromises();expect(wrapper.get('[aria-label="Lesefassung bearbeiten"]').attributes('style')).toContain('24px');
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Original');
  });
  it('shows AI suggestions without editing text and applies only an explicit acceptance', async () => {
    const suggestion = { id: 's1', documentId: 'd1', oldText: 'Original', proposedText: 'Korrigiert', rationale: 'Test', status: 'pending', startByte: 0, endByte: 8, providerName: 'Test', model: 'test' };
    mocks.invoke.mockImplementation(async (cmd: string) => {
      if (cmd === 'restore_project') return fixture();
      if (cmd === 'get_settings') return { providerName: 'Test', baseUrl: 'http://localhost:1234/v1', model: 'test', fontSize: 19, lineHeight: 1.9, hasApiKey: false };
      if (cmd === 'list_suggestions' || cmd === 'list_changes' || cmd === 'list_projects') return [];
      if (cmd === 'check_spelling') return [suggestion];
      if (cmd === 'decide_suggestion') { const p = fixture(); p.documents[0]!.workingText = 'Korrigiert'; p.documents[0]!.revision = 1; return { project: p, documentId: 'd1', suggestions: [{ ...suggestion, status: 'accepted' }] }; }
      return 1;
    });
    await start(); await wrapper.get('.next-step button').trigger('click'); await flushPromises();
    await wrapper.get('.analysis-controls button').trigger('click'); await flushPromises();
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Original');expect(wrapper.get('.suggestion-card del').text()).toBe('Original');
    await wrapper.findAll('.decision-actions button')[0]!.trigger('click'); await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('decide_suggestion', { suggestionId: 's1', accept: true });
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Korrigiert');expect(wrapper.get('.suggestion-status').text()).toContain('Angenommen');
  });
});


describe('Textprüfung und Versionsdetails', () => {
  function configured() {
    mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='restore_project' ? fixture() : cmd==='get_settings' ? {providerName:'Test',baseUrl:'http://localhost:1234/v1',model:'test',fontSize:19,lineHeight:1.9,hasApiKey:false} : []);
  }
  it('checks the whole document without a selection and grammar separately', async()=>{
    configured(); await start(); await wrapper.get('.next-step button').trigger('click'); await flushPromises();
    expect(wrapper.get('.analysis-controls').text()).toContain('Gesamtes Dokument');
    await wrapper.findAll('.analysis-controls button')[0]!.trigger('click'); await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('check_spelling',{documentId:'d1',startByte:null,endByte:null,grammar:false});
    await wrapper.findAll('.analysis-controls button')[1]!.trigger('click'); await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('check_spelling',{documentId:'d1',startByte:null,endByte:null,grammar:true});
  });
  it('converts a Unicode selection to UTF-8 offsets and keeps it when the action gets focus',async()=>{
    configured(); const p=fixture(); p.documents[0]!.workingText='Grüße 👋 fehla'; mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='restore_project'?p:cmd==='get_settings'?{providerName:'Test',baseUrl:'http://localhost:1234/v1',model:'test',fontSize:19,lineHeight:1.9,hasApiKey:false}:[]);
    await start(); mocks.selectionRange={from:9,to:14};wrapper.findComponent(AnnotatedEditor).vm.$emit('selection',{from:9,to:14});
    await wrapper.get('.next-step button').trigger('click'); await flushPromises();
    expect(wrapper.get('.analysis-controls').text()).toContain('Markierte Passage');expect(wrapper.findAll('.analysis-controls button')[0]!.text()).toContain('Auswahl');
    await wrapper.findAll('.analysis-controls button')[0]!.trigger('click'); await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('check_spelling',{documentId:'d1',startByte:13,endByte:18,grammar:false});
  });
  it('offers whole-original English and French translation without saving it automatically',async()=>{
    const book=fixture();book.documents[0]!.sourceKind='txt';book.documents[0]!.originalText='Hello world';book.documents[0]!.workingText='Hello world';
    mocks.invoke.mockImplementation(async(cmd:string)=>cmd==='restore_project'?book:cmd==='get_settings'?{providerName:'Test',baseUrl:'http://localhost:1234/v1',model:'test',fontSize:19,lineHeight:1.9,hasApiKey:false}:cmd==='get_source_structure'?{kind:'paragraphs',entries:[],warnings:[]}:cmd==='translate_original'?'Hallo Welt':[]);
    await start();expect(wrapper.text()).not.toContain('AKTUELLES PROJEKT');expect(wrapper.text()).toContain('GESAMTES ORIGINAL ÜBERSETZEN');
    await wrapper.findAll('.translation-tools button')[0]!.trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('translate_original',{documentId:'d1',expectedRevision:0,sourceLanguage:'Englisch'});
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Hallo Welt');
    expect(mocks.invoke.mock.calls.some(call=>call[0]==='save_original_document')).toBe(false);
  });
  it('shows the original alongside the editor in the checking workspace',async()=>{
    configured(); await start(); await wrapper.get('.next-step button').trigger('click'); await flushPromises();
    await wrapper.findAll('button').find(b=>b.text()==='Original vergleichen')!.trigger('click');
    expect(wrapper.get('.original pre').text()).toBe('Original'); expect(wrapper.find('.suggestions-panel').exists()).toBe(true);
  });
  it('opens the matching history and suggestions on a marked word', async()=>{
    configured(); const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='list_changes'?[{id:'c1',startByte:0,endByte:8,versions:[{text:'Ursprung',revision:0},{text:'Vorher',revision:1},{text:'Original',revision:2}]}]:base(cmd,args));
    await start(); wrapper.findComponent(AnnotatedEditor).vm.$emit('mark',['c:c1']); await flushPromises();
    expect(wrapper.get('.word-details').text()).toContain('Ursprung'); expect(wrapper.get('.word-details').text()).toContain('Vorher');expect(wrapper.get('.word-details').text()).toContain('Aktuell');
    const marks=wrapper.findComponent(AnnotatedEditor).props('marks'); expect(marks[0].color).toBe('orange');
  });
});


describe('Manuelles Speichern und dokumentweiter Verlauf',()=>{
  it('keeps Save enabled after autosave and confirms an explicit no-op save',async()=>{
    await start();expect(wrapper.get('.save-button').attributes('disabled')).toBeUndefined();
    await wrapper.get('.save-button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_document',{documentId:'d1',expectedRevision:0,text:'Original'});
    expect(wrapper.text()).toContain('Gespeichert um');expect(wrapper.get('.save-button').attributes('disabled')).toBeUndefined();
    await wrapper.get('textarea').setValue('Bearbeitet');await vi.advanceTimersByTimeAsync(650);await flushPromises();
    expect(wrapper.get('.save-button').attributes('disabled')).toBeUndefined();expect(wrapper.text()).not.toContain('Gespeichert um');
  });
  it('does not show a successful save when storage rejects the change',async()=>{
    await start();mocks.invoke.mockRejectedValue('Speicherkonflikt');await wrapper.get('textarea').setValue('Behalten');
    await wrapper.get('.save-button').trigger('click');await flushPromises();
    expect(wrapper.text()).not.toContain('Gespeichert um');expect(wrapper.text()).toContain('Speicherkonflikt');
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Behalten');
  });
  it('loads persisted undo and redo availability and invokes the guarded document operation',async()=>{
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='get_history_status'?{canUndo:true,canRedo:true,undoCount:2,redoCount:1}:cmd==='history_step'?{project:fixture(),documentId:'d1',suggestions:[]}:base(cmd,args));
    await start();expect(wrapper.get('.undo-button').attributes('disabled')).toBeUndefined();expect(wrapper.get('.redo-button').attributes('disabled')).toBeUndefined();
    await wrapper.get('.undo-button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('history_step',{documentId:'d1',expectedRevision:0,redo:false});
    await wrapper.get('.redo-button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('history_step',{documentId:'d1',expectedRevision:0,redo:true});
  });
  it('saves a pending draft before Undo and uses the resulting revision',async()=>{
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='history_step'?{project:fixture(),documentId:'d1',suggestions:[]}:base(cmd,args));
    await start();await wrapper.get('textarea').setValue('Letzte Änderung');await wrapper.get('.undo-button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_document',{documentId:'d1',expectedRevision:0,text:'Letzte Änderung'});
    expect(mocks.invoke).toHaveBeenCalledWith('history_step',{documentId:'d1',expectedRevision:1,redo:false});
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Original');
  });
});


describe('Projektliste, Textstart und Export',()=>{
  const entries=[{id:'p1',name:'Testbuch',path:'/test/book',documentCount:2,updatedAt:'2026-10-11 10:00:00',available:true},{id:'p2',name:'Zweite Geschichte',path:'/test/zweites',documentCount:1,updatedAt:'2026-10-11 11:00:00',available:true}];
  it('shows nine recent projects and sorts and filters the complete table',async()=>{
    const books=Array.from({length:10},(_,i)=>({id:`p${i}`,name:`Buch ${i}`,path:`/book/${i}`,documentCount:1,createdAt:'2026-01-01 00:00:00',updatedAt:`2026-10-${String(i+1).padStart(2,'0')} 10:00:00`,voicedPercent:i===0?100:i*10,available:true}));
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='list_projects'?books:base(cmd,args));
    await start();await wrapper.get('.projects-button').trigger('click');await flushPromises();
    expect(wrapper.findAll('.project-compact')).toHaveLength(9);
    expect(wrapper.findAll('.project-table-name')).toHaveLength(10);
    await wrapper.get('.project-filters select').setValue('complete');
    expect(wrapper.findAll('.project-table-name')).toHaveLength(1);
    expect(wrapper.get('.project-table-name').text()).toBe('Buch 0');
    await wrapper.get('.project-filters select').setValue('all');
    await wrapper.get('.project-table th button').trigger('click');
    expect(wrapper.findAll('.project-table-name')[0]!.text()).toBe('Buch 0');
  });
  it('keeps saved projects on the searchable project page and reloads same-id copies by path',async()=>{
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='list_projects'?entries:cmd==='open_project'?{...fixture(),path:'/test/zweites'}:base(cmd,args));
    await start();expect(wrapper.findAll('.project-shortcut')).toHaveLength(0);
    await wrapper.get('.projects-button').trigger('click');await flushPromises();expect(wrapper.findAll('.project-table-name')).toHaveLength(2);
    await wrapper.get('#project-search').setValue('zweite');expect(wrapper.findAll('.project-table-name')).toHaveLength(1);
    await wrapper.get('.project-table-name').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('open_project',{path:'/test/zweites'});expect(wrapper.find('.project-browser').exists()).toBe(false);
    expect(mocks.invoke.mock.calls.filter(call=>call[0]==='list_suggestions')).toHaveLength(2);
  });
  it('creates empty projects, renames them and opens step 01 for PDF import',async()=>{
    let book={...fixture(),name:'Neues Buch',path:'/test/new',documents:[]};
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{
      if(cmd==='create_empty_project') return book;
      if(cmd==='rename_project'){book={...book,name:args.name};return book;}
      if(cmd==='list_projects') return [{id:'p1',name:book.name,path:book.path,available:true,documentCount:0,updatedAt:''}];
      if(cmd==='import_txt') return {...fixture(),path:book.path,name:book.name};
      return base(cmd,args);
    });
    await start();await wrapper.get('.main-tabs button').trigger('click');await flushPromises();
    await wrapper.get('#new-project-name').setValue('Neues Buch');await wrapper.get('.new-project-form').trigger('submit');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('create_empty_project',{name:'Neues Buch',parent:null});expect(wrapper.get('.projects-page').text()).toContain('Neues Buch');
    await wrapper.findAll('.project-row-actions button')[0]!.trigger('click');await wrapper.get('[aria-label="Neuer Projektname"]').setValue('Umbenannt');await wrapper.get('.rename-project-form').trigger('submit');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('rename_project',{path:'/test/new',name:'Umbenannt'});
    await wrapper.findAll('.project-row-actions button')[1]!.trigger('click');await flushPromises();expect(mocks.invoke).toHaveBeenCalledWith('show_project_folder',{path:'/test/new'});
    await wrapper.findAll('.project-import-strip button')[0]!.trigger('click');await flushPromises();
    mocks.open.mockResolvedValue('/test/Text.pdf');await wrapper.get('.import-actions button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('import_txt',{path:'/test/Text.pdf'});expect(wrapper.find('.projects-page').exists()).toBe(false);
  });
  it('still loads the project list when restoring the last folder fails',async()=>{
    const base=mocks.invoke.getMockImplementation()!;mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>{if(cmd==='restore_project')throw 'Ordner fehlt';return base(cmd,args);});
    await start();expect(mocks.invoke).toHaveBeenCalledWith('list_projects');expect(wrapper.find('.projects-page').exists()).toBe(true);
  });
  it('creates a project directly from text with an automatic title without a folder picker',async()=>{
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>{
      if(cmd==='create_text_project'){const p=fixture();p.path='/test/new';p.name='Grüße aus Berlin';p.documents[0]!.workingText='Grüße aus Berlin\n\nMeine Geschichte.';return p;}
      return base(cmd,args);
    });
    await start();await wrapper.findAll('button').find(b=>b.text()==='Neues Projekt')!.trigger('click');
    expect(wrapper.get('#import-title').attributes('required')).toBeUndefined();
    await wrapper.get('#import-author').setValue('Erika Beispiel');await wrapper.get('#import-source').setValue('Beispielausgabe');await wrapper.get('#import-year').setValue('1925');
    await wrapper.get('#paste-text').setValue('Grüße aus Berlin\n\nMeine Geschichte.');
    await wrapper.get('[aria-label="Projekt anlegen"] form').trigger('submit');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('create_text_project',{name:'Grüße aus Berlin',text:'Grüße aus Berlin\n\nMeine Geschichte.',author:'Erika Beispiel',sourceCitation:'Beispielausgabe',publicationYear:1925});expect(mocks.open).not.toHaveBeenCalled();expect(wrapper.find('[aria-label="Projekt anlegen"]').exists()).toBe(false);
  });
  it('exports the latest draft as TXT after saving and confirms only a successful export',async()=>{
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='export_text'?'/exports/Kapitel.txt':base(cmd,args));mocks.save.mockResolvedValue('/exports/Kapitel.txt');
    await start();await wrapper.get('textarea').setValue('Aktuell 👋');await wrapper.get('.export-button').trigger('click');await wrapper.get('.export-text').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_document',{documentId:'d1',expectedRevision:0,text:'Aktuell 👋'});
    expect(mocks.invoke).toHaveBeenCalledWith('export_text',{documentId:'d1',expectedRevision:1,path:'/exports/Kapitel.txt'});
    const commands=mocks.invoke.mock.calls.map(call=>call[0]);expect(commands.indexOf('save_document')).toBeLessThan(commands.indexOf('export_text'));
    expect(wrapper.get('.export-notice').text()).toContain('/exports/Kapitel.txt');
  });
  it('exports a complete project as ZIP and allows importing it from the project browser',async()=>{
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='export_project'?'/exports/Projekt.zip':cmd==='import_project_archive'?{...fixture(),path:'/test/imported'}:base(cmd,args));
    mocks.save.mockResolvedValue('/exports/Projekt.zip');mocks.open.mockResolvedValue('/exports/Projekt.zip');
    await start();await wrapper.get('.export-button').trigger('click');expect(wrapper.get('.export-project').text()).toContain('frühere Versionen');await wrapper.get('.export-project').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('export_project',{path:'/exports/Projekt.zip'});
    await wrapper.get('.projects-button').trigger('click');await flushPromises();await wrapper.findAll('.project-browser-tools button').find(b=>b.text()==='Projekt-ZIP importieren')!.trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('import_project_archive',{path:'/exports/Projekt.zip'});
  });
  it('cancellation never starts export and failed imports retain the current project',async()=>{
    await start();mocks.save.mockResolvedValue(null);await wrapper.get('.export-button').trigger('click');await wrapper.get('.export-text').trigger('click');await flushPromises();
    expect(mocks.invoke.mock.calls.some(call=>call[0]==='export_text')).toBe(false);
    await wrapper.get('[aria-label="Export schließen"]').trigger('click');await wrapper.get('.projects-button').trigger('click');await flushPromises();
    const base=mocks.invoke.getMockImplementation()!;mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>{if(cmd==='import_project_archive')throw 'Archiv beschädigt';return base(cmd,args);});mocks.open.mockResolvedValue('/test/bad.zip');
    await wrapper.findAll('.project-browser-tools button').find(b=>b.text()==='Projekt-ZIP importieren')!.trigger('click');await flushPromises();
    expect(wrapper.text()).toContain('Archiv beschädigt');expect((wrapper.get('[aria-label="Lesefassung bearbeiten"]').element as HTMLTextAreaElement).value).toBe('Original');
  });
});


describe('Absatznavigation, Cursor und Suche',()=>{
  it('restores a Unicode cursor and navigates exact paragraph starts',async()=>{
    const original=mocks.invoke.getMockImplementation()!;
    const book=fixture();book.documents[0]!.workingText='😀 Anfang\r\n\r\nÄ Ende';
    mocks.invoke.mockImplementation((cmd:string,args:unknown)=>cmd==='restore_project'?book:cmd==='get_cursor'?{startByte:16,endByte:16}:original(cmd,args));
    await start();
    expect(mocks.select).toHaveBeenCalledWith(14,14,false);
    await wrapper.get('[aria-label="Absatz auswählen"]').setValue('1');
    expect(mocks.select).toHaveBeenCalledWith(13,13);
  });
  it('saves a selection before switching documents without creating a text revision',async()=>{
    await start();wrapper.findComponent(AnnotatedEditor).vm.$emit('selection',{from:2,to:5});
    await wrapper.findAll('.document-link')[1]!.trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_cursor',{documentId:'d1',expectedRevision:0,startByte:2,endByte:5});
    expect(mocks.invoke.mock.calls.filter(c=>c[0]==='save_document')).toHaveLength(0);
    expect(mocks.invoke.mock.calls.findIndex(c=>c[0]==='save_cursor')).toBeLessThan(mocks.invoke.mock.calls.findIndex(c=>c[0]==='get_cursor' && c[1].documentId==='d2'));
  });
  it('searches old versions, jumps to current anchors and disables stale hits',async()=>{
    await start();const original=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation((cmd:string,args:unknown)=>cmd==='search_project'?{hits:[{documentId:'d1',title:'Kapitel eins',revision:0,startByte:1,endByte:4,context:'Original',changeId:'change1',versions:[{text:'Früher',revision:0},{text:'rig',revision:1}]}],truncated:false}:cmd==='list_changes'?[{id:'change1',startByte:1,endByte:4,versions:[{text:'Früher',revision:0},{text:'rig',revision:1}]}]:original(cmd,args));
    await wrapper.get('.search-button').trigger('click');await wrapper.get('#text-search').setValue('Früher');
    await wrapper.get('[aria-label="Suchbereich"]').setValue('true');
    await wrapper.get('.text-search-panel form').trigger('submit');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('search_project',{query:'Früher',changesOnly:true,caseSensitive:false});
    await wrapper.get('.search-hit').trigger('click');await flushPromises();
    expect(mocks.select).toHaveBeenCalledWith(1,4);expect(wrapper.get('.word-details').text()).toContain('Früher');
    await wrapper.get('#text-search').setValue('Andere Suche');
    expect(wrapper.get('.search-hit').attributes('disabled')).toBeDefined();
    expect(wrapper.text()).toContain('Bitte erneut suchen');
  });
  it('opens the German project search with the standard shortcut',async()=>{
    await start();window.dispatchEvent(new KeyboardEvent('keydown',{key:'f',metaKey:true,cancelable:true}));await flushPromises();
    expect(wrapper.find('#text-search').exists()).toBe(true);
  });
});

it('opens blocks after flushing the draft, returns to text and saves pending direction before close',async()=>{
 await start();const original=mocks.invoke.getMockImplementation()!;
 const blocks={generation:0,revision:1,currentRevision:1,stale:false,canUndo:false,canRedo:false,characters:[],blocks:[{id:'b1',startByte:0,endByte:12,text:'Neuer Text',characterId:null,direction:'',note:'Vorhandene Notiz',pace:1,pauseMs:0,reviewRequired:false}]};
 mocks.invoke.mockImplementation((cmd:string,args:unknown)=>cmd==='get_block_workspace'?blocks:cmd==='edit_blocks'?{...blocks,generation:1,blocks:[{...blocks.blocks[0]!,direction:'ruhig'}]}:original(cmd,args));
 await wrapper.get('textarea').setValue('Neuer Text');
 await wrapper.findAll('.workflow-nav button').find(b=>b.text().includes('Blöcke & Stimmen'))!.trigger('click');await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('save_document',{documentId:'d1',expectedRevision:0,text:'Neuer Text'});
 expect(wrapper.find('[aria-label="Blöcke und Stimmen"]').exists()).toBe(true);
 await wrapper.get('.edit-block-assignment').trigger('click');await wrapper.get('#block-direction').setValue('ruhig');await mocks.close.mock.calls[0]![0]({preventDefault:vi.fn()});await flushPromises();
 expect(mocks.invoke).toHaveBeenCalledWith('edit_blocks',{documentId:'d1',expectedGeneration:0,expectedRevision:1,operation:{kind:'configure',blockId:'b1',characterId:null,direction:'ruhig',note:'Vorhandene Notiz',pace:1,pauseMs:0,cues:[],overrideCues:true}});
 expect(mocks.destroy).toHaveBeenCalled();
});

describe('Kompakte Navigation und PDF-Randzeilen',()=>{
  it('keeps workflow beside main tabs and paragraph navigation in the library',async()=>{
    await start();expect(wrapper.find('.main-tabs .workflow-nav').exists()).toBe(true);
    expect(wrapper.find('.library .text-navigation').exists()).toBe(true);
    expect(wrapper.find('.writing-room>.workflow-nav').exists()).toBe(false);
    expect(wrapper.get('.document-caption h1').text()).toBe('Kapitel eins');
  });
  it('previews PDF lines unchecked and excludes only explicitly chosen groups',async()=>{
    const book=fixture();book.documents[0]!.sourcePath='sources/source.pdf';book.documents[0]!.workingText='Kopf\nInhalt\nKopf';
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>{
      if(cmd==='restore_project') return book;
      if(cmd==='inspect_pdf_repeats') return [{id:'margin:Kopf',label:'Kopf',count:2,origin:'PDF-Seitenrand',examples:['Zeile 1: Kopf','Zeile 3: Kopf']}];
      if(cmd==='exclude_pdf_repeats'){const cleaned=fixture();cleaned.documents[0]!.sourcePath='sources/source.pdf';cleaned.documents[0]!.workingText='Inhalt';cleaned.documents[0]!.revision=1;return cleaned;}
      return base(cmd,args);
    });
    await start();await wrapper.get('.pdf-cleanup-button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('inspect_pdf_repeats',{documentId:'d1',expectedRevision:0,selectedLine:null});
    expect(wrapper.get('.pdf-cleanup-dialog>.primary').attributes('disabled')).toBeDefined();
    expect(mocks.invoke.mock.calls.some(c=>c[0]==='exclude_pdf_repeats')).toBe(false);
    await wrapper.get('.pdf-repeat-list input').setValue(true);await wrapper.get('.pdf-cleanup-dialog>.primary').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('exclude_pdf_repeats',{documentId:'d1',expectedRevision:0,candidateIds:['margin:Kopf'],selectedLine:null});
    expect(wrapper.find('.pdf-cleanup-dialog').exists()).toBe(false);expect(wrapper.get('[aria-label="Lesefassung bearbeiten"]').element).toHaveProperty('value','Inhalt');
  });
});

describe('Theme-Vorschau',()=>{
  it('previews colors across the app and saves them when settings close',async()=>{
    await start();await wrapper.get('.config-button').trigger('click');await flushPromises();
    const original=mocks.invoke.getMockImplementation()!;mocks.invoke.mockImplementation(async(cmd:string,args:any)=>cmd==='save_settings'?{...args.settings,hasApiKey:false}:original(cmd,args));
    await wrapper.get('#tab-themes').trigger('click');await wrapper.get('#color-accent').setValue('#713bb8');
    expect(wrapper.get('.studio').attributes('style')).toContain('--accent: #713bb8');
    await wrapper.get('[aria-label="Zur Werkstatt zurück"]').trigger('click');await flushPromises();
    expect(wrapper.get('.studio').attributes('style')).toContain('--accent: #713bb8');
    expect(mocks.invoke.mock.calls.some(c=>c[0]==='save_settings')).toBe(true);
  });
});

describe('Original und Arbeitsfassung getrennt',()=>{
  it('saves edits on step 01 as the new original and synchronizes the working version',async()=>{
    const p=fixture();p.documents[0]!.sourceKind='epub';p.documents[0]!.workingText='Arbeitsfassung';
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{if(cmd==='restore_project')return p;if(cmd==='get_source_structure')return {kind:'chapters',entries:[{label:'Anfang',startByte:0,endByte:8}],warnings:[]};if(cmd==='save_original_document'){const updated=structuredClone(p);updated.documents[0]!.originalText=args.text;updated.documents[0]!.workingText=args.text;updated.documents[0]!.revision=1;return updated;}return base(cmd,args);});
    vi.spyOn(window,'confirm').mockReturnValue(true);
    await start();expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Original');
    expect(wrapper.get('.save-button').attributes('disabled')).toBeDefined();expect(wrapper.find('.search-button').exists()).toBe(false);
    await wrapper.get('textarea').setValue('Neues Original');await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.invoke.mock.calls.some(c=>c[0]==='save_document' || c[0]==='save_cursor')).toBe(false);
    await wrapper.get('.save-button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_original_document',{documentId:'d1',expectedRevision:0,text:'Neues Original'});
    await wrapper.findAll('.workflow-nav button')[1]!.trigger('click');await flushPromises();
    expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Neues Original');
    expect(wrapper.find('.import-actions').exists()).toBe(false);
  });
  it('offers EPUB only through the original import step and navigates chapter byte offsets',async()=>{
    const p=fixture();p.documents[0]!.sourceKind='epub';p.documents[0]!.originalText='Äpfel\n\nKapitel zwei';
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='restore_project'?p:cmd==='get_source_structure'?{kind:'chapters',entries:[{label:'Eins',startByte:0,endByte:6},{label:'Zwei',startByte:8,endByte:20}],warnings:[]}:base(cmd,args));
    await start();await wrapper.get('[aria-label="Kapitel auswählen"]').setValue('1');
    expect(mocks.select).toHaveBeenCalledWith(7,7);
    await wrapper.get('.import-actions button').trigger('click');await flushPromises();
    expect(mocks.open.mock.calls[0]![0].filters[0].extensions).toEqual(['pdf','txt','epub']);
  });
  it('edits and persists author, source citation and year without changing the original draft',async()=>{
    const p=fixture();p.documents[0]!.sourceKind='txt';p.documents[0]!.author='Alt';p.documents[0]!.sourceCitation='Erste Ausgabe';p.documents[0]!.publicationYear=1900;
    const base=mocks.invoke.getMockImplementation()!;
    mocks.invoke.mockImplementation(async(cmd:string,args:any)=>{if(cmd==='restore_project')return p;if(cmd==='get_source_structure')return {kind:'paragraphs',entries:[],warnings:[]};if(cmd==='save_document_metadata'){const updated=structuredClone(p);Object.assign(updated.documents[0]!,{author:args.author,sourceCitation:args.sourceCitation,publicationYear:args.publicationYear});return updated;}return base(cmd,args);});
    await start();expect((wrapper.get('#source-author').element as HTMLInputElement).value).toBe('Alt');await wrapper.get('#source-author').setValue('Neu');await wrapper.get('#source-year').setValue('1925');await wrapper.get('.source-metadata button').trigger('click');await flushPromises();
    expect(mocks.invoke).toHaveBeenCalledWith('save_document_metadata',{documentId:'d1',author:'Neu',sourceCitation:'Erste Ausgabe',publicationYear:1925});expect((wrapper.get('textarea').element as HTMLTextAreaElement).value).toBe('Original');
  });
});

describe('Offene zentrale Stimmenkonfiguration',()=>{
 it('protects unsaved voice descriptions when the application closes',async()=>{
  const lib={sampleText:'Hallo',voices:[],samples:[],presets:[]};const base=mocks.invoke.getMockImplementation()!;
  mocks.invoke.mockImplementation(async(cmd:string,args:unknown)=>cmd==='get_settings'?{providerName:'Test',baseUrl:'',model:'',fontSize:19,lineHeight:1.9,hasApiKey:false,ttsProfiles:[{id:'one',name:'Studio',adapter:'openai',baseUrl:'https://api.openai.com/v1',model:'tts-1',voiceId:'coral',format:'wav'}]}:cmd==='get_voice_library'||cmd==='import_legacy_voice_presets'?lib:base(cmd,args));
  await start();await wrapper.get('.config-button').trigger('click');await flushPromises();await wrapper.get('#tab-voice').trigger('click');await wrapper.findAll('button').find(b=>b.text()==='＋ Neue Voice')!.trigger('click');await wrapper.get('#voice-name').setValue('Nicht verlieren');
  await mocks.close.mock.calls[0]![0]({preventDefault:vi.fn()});expect(mocks.destroy).not.toHaveBeenCalled();expect(wrapper.get('#voice-name').element).toHaveProperty('value','Nicht verlieren');
 });
});
