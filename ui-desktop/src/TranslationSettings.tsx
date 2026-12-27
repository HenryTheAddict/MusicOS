import ThemedChoice from './ThemedChoice';
import ThemedSwitch from './ThemedSwitch';
import {useExtensions} from './extensions/store';
import {languageName,systemLanguage,translationLanguages,translationSettings} from './lyricTranslation';
import type {Preferences} from './types';
const mac=/Mac/.test(navigator.platform);
export default function TranslationSettings({preferences,onChange}:{preferences:Preferences;onChange:(preferences:Preferences)=>void}){
 const value=translationSettings(preferences),translators=useExtensions().filter(item=>item.translator&&item.enabled);
 const change=(patch:Partial<typeof value>)=>onChange({...preferences,lyric_translation:{...value,...patch}});
 const providers=[{value:'system',label:mac?'This Mac':'None installed'},...translators.map(item=>({value:item.id,label:item.name}))];
 if(!providers.some(item=>item.value===value.provider))providers.push({value:value.provider,label:'Turned off or removed'});
 return <article className="settings-tile translation-tile"><div className="settings-summary"><h2>Lyric translation</h2><p>{value.provider!=='system'?'Lyrics are sent to the translator you chose.':mac?'Shown under each line. Translated on this Mac, so lyrics stay private. Needs macOS 26 or later.':'Shown under each line. Add a translator in Extensions to use it on this computer.'}</p></div>
  <ThemedSwitch label="Translate lyrics" checked={value.enabled} onChange={enabled=>change({enabled})}/>
  <div className="settings-group-row"><span>Translate into</span><ThemedChoice label="Translation language" value={value.language} onChange={language=>change({language})} options={[{value:'',label:`Automatic (${languageName(systemLanguage())})`},...translationLanguages.map(tag=>({value:tag,label:languageName(tag)})).sort((a,b)=>a.label.localeCompare(b.label))]}/></div>
  {(translators.length>0||value.provider!=='system')&&<div className="settings-group-row"><span>Translator</span><ThemedChoice label="Translator" value={value.provider} onChange={provider=>change({provider})} options={providers}/></div>}
 </article>;
}
