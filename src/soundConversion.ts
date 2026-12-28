import {invoke} from '@tauri-apps/api/core';

interface SoundConversionPlan {
 sourcePath:string;
 outputPath:string;
 sourceFormat:string;
}

export async function confirmSoundConversion(path:string):Promise<string|null> {
 const plan=await invoke<SoundConversionPlan>('plan_sound_conversion',{path});
 const confirmed=window.confirm(`Sounddatei für Page Reader konvertieren?\n\nOriginal (${plan.sourceFormat.toUpperCase()}):\n${plan.sourcePath}\n\nNeue Datei (16-Bit-PCM-WAV):\n${plan.outputPath}\n\nDas Original bleibt erhalten. Die neue Datei wird neben dem Original gespeichert und anschließend ins Projekt übernommen.`);
 if(!confirmed)return null;
 return invoke<string>('convert_sound_file',{path:plan.sourcePath,outputPath:plan.outputPath});
}
