import {createContext,useContext} from 'react';
import type {LyricTranslation} from './lyricTranslation';
/** Every lyrics view shares one translation setting, wherever it is mounted. */
export const TranslationContext=createContext<{settings?:LyricTranslation;toggle?:()=>void}>({});
export const useTranslationControl=()=>useContext(TranslationContext);
