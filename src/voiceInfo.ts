import type {LibraryVoice,VoiceAssignment} from './types';
export const ages:Record<string,string>={'':'Alter offen',child:'Kind',teen:'Jugendlich',adult:'Erwachsen',senior:'Großeltern'};
export const genders:Record<string,string>={'':'Geschlecht offen',female:'Weiblich',male:'Männlich',androgynous:'Androgyn'};
export function voiceLabel(voice:Pick<LibraryVoice,'name'|'voiceId'|'age'|'gender'> & {providerName?:string}) {return `${voice.name || voice.providerName || voice.voiceId} · ${genders[voice.gender] ?? genders['']} · ${ages[voice.age] ?? ages['']}`;}
export function libraryAssignment(voice:LibraryVoice,profile:{id:string;name:string;model:string}):VoiceAssignment {return {provider:`profile:${profile.id}`,providerName:profile.name,model:profile.model,voiceId:voice.voiceId,name:voice.name || voice.providerName || voice.voiceId,age:voice.age,gender:voice.gender,description:voice.description};}
export const sampleDate=(value:string)=>new Date(Number(value)*1000).toLocaleString('de-DE');
