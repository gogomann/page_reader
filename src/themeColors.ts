import type { ThemePalette, Settings } from './types';
export const colorGroups = [
  {name:'Flächen & Text',fields:[['background','App-Hintergrund'],['paper','Lesefläche & Dialoge'],['sidebar','Seitenleisten'],['ink','Text'],['muted','Hinweise & Nebeninfos'],['line','Rahmen & Trennlinien']]},
  {name:'Buttons & Auswahl',fields:[['accent','Hauptbutton · Hintergrund'],['accentText','Hauptbutton · Text'],['accentHover','Hauptbutton · Hover'],['button','Standardbutton · Hintergrund'],['buttonText','Standardbutton · Text'],['buttonHover','Standardbutton · Hover'],['selectedBg','Aktive Tabs & Auswahl'],['selectedText','Aktive Tabs · Text']]},
  {name:'Textmarkierungen',fields:[['error','Fehler · bisher Rot'],['success','Neueste Version · bisher Grün'],['versions','Mehrere Versionen · bisher Orange']]},
] as const;
const paper:ThemePalette={background:'#f6f5f0',paper:'#faf9f5',sidebar:'#eeefe8',ink:'#303a36',muted:'#787d76',line:'#dedfd5',accent:'#375e4b',accentText:'#ffffff',accentHover:'#244734',button:'#eeefe8',buttonText:'#303a36',buttonHover:'#e2e9dc',selectedBg:'#dde4d8',selectedText:'#284a37',error:'#ca4743',success:'#3b915b',versions:'#d58b2c'};
export const palettes:Record<string,ThemePalette>={paper,light:{...paper,background:'#f4f7fa',paper:'#ffffff',sidebar:'#edf2f6',ink:'#233344',muted:'#607182',line:'#d5dfe7',accent:'#2d577a',accentHover:'#21425e',button:'#edf2f6',buttonText:'#233344',buttonHover:'#dce7ef',selectedBg:'#dce7ef',selectedText:'#21425e'},dark:{...paper,background:'#181d1a',paper:'#202622',sidebar:'#252e27',ink:'#e0e6db',muted:'#a6b2a3',line:'#475347',accent:'#a5c791',accentText:'#182316',accentHover:'#bed9ad',button:'#303d32',buttonText:'#e0e6db',buttonHover:'#42543a',selectedBg:'#42543a',selectedText:'#e0e6db',error:'#ef8580',success:'#83c79a',versions:'#eab763'}};
export const validColor=(value:string)=>/^#[0-9a-f]{6}$/i.test(value);
export function palette(settings:Pick<Settings,'theme'|'themeColors'|'themeVersions'>):ThemePalette {
  const theme=settings.theme ?? 'paper';const baseTheme=settings.themeVersions?.find(v=>v.id===theme)?.baseTheme ?? theme;const base={...palettes[baseTheme] ?? paper};
  for(const [key,value]of Object.entries(settings.themeColors?.[theme] ?? {})) {
    if(key in base && typeof value==='string' && validColor(value)) base[key as keyof ThemePalette]=value;
  }
  return base;
}
export function themeVariables(settings:Pick<Settings,'theme'|'themeColors'|'themeVersions'>):Record<string,string> {
  const p=palette(settings);return Object.fromEntries(Object.entries(p).map(([key,value])=>[`--${key.replace(/[A-Z]/g,c=>`-${c.toLowerCase()}`)}`,value]));
}
