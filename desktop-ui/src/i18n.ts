// HaramBlur System - Internationalization (en, ar, tr, ur with RTL/LTR)
// Copyright (C) HaramBlur System Contributors (AGPL-3.0-only)
// Derived from https://github.com/alganzory/HaramBlur (src/translations.js)

import type { Language } from './types';

export interface TranslationDict {
  dir: 'ltr' | 'rtl';
  appTitle: string;
  capturingActive: string;
  captureStopped: string;
  peekActive: string;
  navDashboard: string;
  navDetection: string;
  navDisplay: string;
  navApp: string;
  navPerformance: string;
  protectionActive: string;
  protectionPaused: string;
  startProtection: string;
  stopProtection: string;
  aiEngine: string;
  processingFps: string;
  cpuUsage: string;
  ramUsage: string;
  gpuUsage: string;
  activeDetections: string;
  droppedFrames: string;
  detectionCategories: string;
  blurNsfw: string;
  blurFemale: string;
  blurMale: string;
  minFaceAge: string;
  facePadding: string;
  strictness: string;
  confidenceThreshold: string;
  blurIntensity: string;
  grayscaleToggle: string;
  detectionMode: string;
  blurStyle: string;
  gaussian: string;
  pixelation: string;
  monitorSelection: string;
  multiMonitorMode: string;
  startWithSystem: string;
  holdToPeekHotkey: string;
  pauseResumeHotkey: string;
  excludedApps: string;
  addExcludedApp: string;
  offlineMode: string;
  languageLabel: string;
  themeLabel: string;
  processingResolution: string;
  frameInterval: string;
  backendLabel: string;
  performanceProfile: string;
}

export const TRANSLATIONS: Record<Language, TranslationDict> = {
  en: {
    dir: 'ltr',
    appTitle: 'HaramBlur System',
    capturingActive: 'Screen Capture Active',
    captureStopped: 'Capture Stopped',
    peekActive: 'Hold-to-Peek Active',
    navDashboard: 'Dashboard',
    navDetection: 'Detection',
    navDisplay: 'Display',
    navApp: 'Application',
    navPerformance: 'Performance',
    protectionActive: 'Protection Active',
    protectionPaused: 'Protection Paused',
    startProtection: 'Start Protection',
    stopProtection: 'Stop Protection',
    aiEngine: 'AI Engine',
    processingFps: 'Processing FPS',
    cpuUsage: 'CPU Usage',
    ramUsage: 'RAM Usage',
    gpuUsage: 'GPU Usage',
    activeDetections: 'Active Detections',
    droppedFrames: 'Dropped Frames',
    detectionCategories: 'Detection Categories',
    blurNsfw: 'Blur NSFW / Explicit Content',
    blurFemale: 'Blur Adult Female Faces',
    blurMale: 'Blur Adult Male Faces',
    minFaceAge: 'Minimum Face Age Filter',
    facePadding: 'Face Box Padding (%)',
    strictness: 'Strictness / Sensitivity',
    confidenceThreshold: 'Confidence Threshold',
    blurIntensity: 'Blur Intensity',
    grayscaleToggle: 'Grayscale Desaturation',
    detectionMode: 'Detection Mode',
    blurStyle: 'Blur Style',
    gaussian: 'Gaussian Blur',
    pixelation: 'Pixelation',
    monitorSelection: 'Monitor Selection',
    multiMonitorMode: 'Multi-Monitor Mode',
    startWithSystem: 'Start with System',
    holdToPeekHotkey: 'Hold-to-Peek Hotkey',
    pauseResumeHotkey: 'Pause / Resume Hotkey',
    excludedApps: 'Excluded Applications',
    addExcludedApp: 'Add App ID / Class',
    offlineMode: 'Offline Mode (Locked)',
    languageLabel: 'Language',
    themeLabel: 'Theme',
    processingResolution: 'Processing Resolution',
    frameInterval: 'Frame Sampling Interval (ms)',
    backendLabel: 'Inference Backend',
    performanceProfile: 'Performance Profile',
  },
  ar: {
    dir: 'rtl',
    appTitle: 'حرام بلور للنظام',
    capturingActive: 'التقاط الشاشة نشط',
    captureStopped: 'الالتقاط متوقف',
    peekActive: 'وضع المعاينة المؤقتة نشط',
    navDashboard: 'لوحة التحكم',
    navDetection: 'الكشف',
    navDisplay: 'العرض',
    navApp: 'التطبيق',
    navPerformance: 'الأداء',
    protectionActive: 'الحماية مفعلة',
    protectionPaused: 'الحماية متوقفة',
    startProtection: 'تشغيل الحماية',
    stopProtection: 'إيقاف الحماية',
    aiEngine: 'محرك الذكاء الاصطناعي',
    processingFps: 'معدل المعالجة (FPS)',
    cpuUsage: 'استخدام المعالج',
    ramUsage: 'استخدام الذاكرة',
    gpuUsage: 'استخدام البطاقة الرسومية',
    activeDetections: 'العناصر المموهة حالياً',
    droppedFrames: 'الإطارات المتجاوزة',
    detectionCategories: 'فئات الكشف',
    blurNsfw: 'تمويه المحتوى غير اللائق',
    blurFemale: 'تمويه وجوه النساء البالغات',
    blurMale: 'تمويه وجوه الرجال البالغين',
    minFaceAge: 'الحد الأدنى للعمر',
    facePadding: 'توسيع إطار الوجه (%)',
    strictness: 'الحساسية والصرامة',
    confidenceThreshold: 'عتبة الثقة',
    blurIntensity: 'شدة التمويه',
    grayscaleToggle: 'تدرج رمادي',
    detectionMode: 'وضع الكشف',
    blurStyle: 'نمط التمويه',
    gaussian: 'تمويه غاوسي',
    pixelation: 'بكسلة',
    monitorSelection: 'اختيار الشاشات',
    multiMonitorMode: 'وضع الشاشات المتعددة',
    startWithSystem: 'التشغيل مع النظام',
    holdToPeekHotkey: 'اختصار المعاينة بالضغط',
    pauseResumeHotkey: 'اختصار الإيقاف والاستئناف',
    excludedApps: 'التطبيقات المستثناة',
    addExcludedApp: 'إضافة معرف التطبيق',
    offlineMode: 'الوضع المحلي (دون إنترنت)',
    languageLabel: 'اللغة',
    themeLabel: 'المظهر',
    processingResolution: 'دقة المعالجة',
    frameInterval: 'فاصل أخذ العينات (مللي ثانية)',
    backendLabel: 'محرك الاستدلال',
    performanceProfile: 'ملف الأداء',
  },
  tr: {
    dir: 'ltr',
    appTitle: 'HaramBlur Sistem',
    capturingActive: 'Ekran Yakalama Aktif',
    captureStopped: 'Yakalama Durduruldu',
    peekActive: 'Geçici Bakış Aktif',
    navDashboard: 'Panel',
    navDetection: 'Algılama',
    navDisplay: 'Ekran',
    navApp: 'Uygulama',
    navPerformance: 'Performans',
    protectionActive: 'Koruma Aktif',
    protectionPaused: 'Koruma Duraklatıldı',
    startProtection: 'Korumayı Başlat',
    stopProtection: 'Korumayı Durdur',
    aiEngine: 'Yapay Zeka Motoru',
    processingFps: 'İşleme FPS',
    cpuUsage: 'CPU Kullanımı',
    ramUsage: 'RAM Kullanımı',
    gpuUsage: 'GPU Kullanımı',
    activeDetections: 'Aktif Algılamalar',
    droppedFrames: 'Atlanan Kareler',
    detectionCategories: 'Algılama Kategorileri',
    blurNsfw: 'Uygunsuz İçeriği Bulanıklaştır',
    blurFemale: 'Yetişkin Kadın Yüzlerini Bulanıklaştır',
    blurMale: 'Yetişkin Erkek Yüzlerini Bulanıklaştır',
    minFaceAge: 'Minimum Yaş Filtresi',
    facePadding: 'Yüz Kutusu Payı (%)',
    strictness: 'Hassasiyet',
    confidenceThreshold: 'Güven Eşiği',
    blurIntensity: 'Bulanıklık Yoğunluğu',
    grayscaleToggle: 'Gri Tonlama',
    detectionMode: 'Algılama Modu',
    blurStyle: 'Bulanıklık Stili',
    gaussian: 'Gauss Bulanıklığı',
    pixelation: 'Pikselleştirme',
    monitorSelection: 'Monitör Seçimi',
    multiMonitorMode: 'Çoklu Monitör Modu',
    startWithSystem: 'Sistemle Başlat',
    holdToPeekHotkey: 'Basılı Tut-Bak Kısayolu',
    pauseResumeHotkey: 'Duraklat / Devam Kısayolu',
    excludedApps: 'Hariç Tutulan Uygulamalar',
    addExcludedApp: 'Uygulama Sınıfı Ekle',
    offlineMode: 'Çevrimdışı Mod (Kilitli)',
    languageLabel: 'Dil',
    themeLabel: 'Tema',
    processingResolution: 'İşleme Çözünürlüğü',
    frameInterval: 'Kare Örnekleme Aralığı (ms)',
    backendLabel: 'Çıkarım Motoru',
    performanceProfile: 'Performans Profili',
  },
  ur: {
    dir: 'rtl',
    appTitle: 'حرام بلر سسٹم',
    capturingActive: 'اسکرین کیپچر فعال ہے',
    captureStopped: 'کیپچر بند ہے',
    peekActive: 'عارضی جھلک فعال ہے',
    navDashboard: 'ڈیش بورڈ',
    navDetection: 'شناخت',
    navDisplay: 'ڈسپلے',
    navApp: 'ایپلیکیشن',
    navPerformance: 'کارکردگی',
    protectionActive: 'تحفظ فعال ہے',
    protectionPaused: 'تحفظ موقوف ہے',
    startProtection: 'تحفظ شروع کریں',
    stopProtection: 'تحفظ روکیں',
    aiEngine: 'اے آئی انجن',
    processingFps: 'پروسیسنگ ایف پی ایس',
    cpuUsage: 'سی پی یو استعمال',
    ramUsage: 'ریم استعمال',
    gpuUsage: 'جی پی یو استعمال',
    activeDetections: 'موجودہ دھندلاہٹ',
    droppedFrames: 'چھوڑے گئے فریمز',
    detectionCategories: 'شناخت کے زمرے',
    blurNsfw: 'نامناسب مواد دھندلا کریں',
    blurFemale: 'بالغ خواتین کے چہرے دھندلے کریں',
    blurMale: 'بالغ مردوں کے چہرے دھندلے کریں',
    minFaceAge: 'کم از کم عمر فلٹر',
    facePadding: 'چہرے کے باکس کی گنجائش (%)',
    strictness: 'حساسیت',
    confidenceThreshold: 'اعتماد کی حد',
    blurIntensity: 'دھندلاہٹ کی شدت',
    grayscaleToggle: 'گرے اسکیل',
    detectionMode: 'شناخت کا انداز',
    blurStyle: 'دھندلاہٹ کا انداز',
    gaussian: 'گوشین بلر',
    pixelation: 'پکسلیشن',
    monitorSelection: 'مانیٹر انتخاب',
    multiMonitorMode: 'ملٹی مانیٹر موڈ',
    startWithSystem: 'سسٹم کے ساتھ شروع کریں',
    holdToPeekHotkey: 'ہولڈ ٹو پیک ہاٹ کی',
    pauseResumeHotkey: 'توقف / بحالی ہاٹ کی',
    excludedApps: 'مستثنیٰ ایپس',
    addExcludedApp: 'ایپ کلاس شامل کریں',
    offlineMode: 'آف لائن موڈ (مقفل)',
    languageLabel: 'زبان',
    themeLabel: 'تھیم',
    processingResolution: 'پروسیسنگ ریزولوشن',
    frameInterval: 'فریم وقفہ (ms)',
    backendLabel: 'انفرنس بیک اینڈ',
    performanceProfile: 'کارکردگی پروفائل',
  },
};
