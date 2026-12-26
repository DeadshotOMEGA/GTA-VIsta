import i18n from 'i18next'
import { initReactI18next } from 'react-i18next'
import { frameworksEn } from './frameworks'
import { checksEn } from './diagnostics'
import { installationEn } from './installation'
import { appearanceEn } from './appearance'
import { libraryEn } from './library'
import { previewEn } from './preview'
import { bindingEn } from './keyBindings'
import en from './en.json'

void i18n.use(initReactI18next).init({
  resources: {
    en: { translation: { ...en, bindings: bindingEn, library: libraryEn, preview: previewEn, frameworks: frameworksEn, checks: checksEn, installation: installationEn, appearance: appearanceEn } },
  },
  lng: 'en',
  supportedLngs: ['en'],
  fallbackLng: 'en',
  interpolation: { escapeValue: false },
  returnNull: false,
})

export default i18n
