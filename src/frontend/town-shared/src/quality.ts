// 地图画质只影响本机画面，选择存在浏览器里。
import { isTouch } from './platform'

export type QualityChoice = 'auto' | 'ultra' | 'high' | 'mid' | 'low' | 'compat'
export type Quality = Exclude<QualityChoice, 'auto' | 'compat'>

const KEY = 'town-2d:hd-quality'
export const CHOICES: QualityChoice[] = ['auto', 'ultra', 'high', 'mid', 'low', 'compat']

export const qualityLabels: Record<QualityChoice, string> = {
  auto: '自动',
  ultra: '极致',
  high: '高',
  mid: '中',
  low: '低',
  compat: '兼容',
}
export const qualityNotes: Record<QualityChoice, string> = {
  compat: '平面地图，关闭画面特效，保留角色操控、寻路和玩法提示',
  auto: '手机、平板从「中」开始，电脑从「高」开始，软件渲染从「低」开始；持续卡顿时逐档降低',
  ultra: '给 Apple 芯片和独立显卡的电脑：体积光、倒影更细，散景采样加倍，草丛最密',
  high: '最高 2 倍分辨率：散景景深、体积光和晨雾、水面倒影、多重采样都开',
  mid: '最高 1.5 倍分辨率：两遍高斯的移轴模糊，海面只反射天色，草丛一半',
  low: '绘制长边最多 1280 像素，简化水面、光照和动画，静止时按需刷新',
}

export function storedQuality(): QualityChoice {
  try {
    const value = localStorage.getItem(KEY) as QualityChoice | null
    return value && CHOICES.includes(value) ? value : 'auto'
  } catch {
    return 'auto'
  }
}

export function saveQuality(choice: QualityChoice) {
  try {
    localStorage.setItem(KEY, choice)
  } catch {
    // 存储不可用时只本次生效
  }
}

/** 选择初始档位。软件渲染由已创建的 WebGL 上下文提供名称。 */
export function effectiveQuality(choice = storedQuality(), renderer = ''): Quality {
  if (choice === 'compat') return 'low'
  if (choice !== 'auto') return choice
  const software = /microsoft basic render driver|\bwarp\b|swiftshader|llvmpipe|softpipe|software (rasterizer|renderer)/i
  if (software.test(renderer)) return 'low'
  return isTouch() ? 'mid' : 'high'
}

/** 这一档的像素比上限 */
export function pixelRatioCap(quality: Quality) {
  return quality === 'ultra' || quality === 'high' ? 2 : quality === 'mid' ? 1.5 : 1
}

/** CSS 尺寸不变，只限制立体场景的绘制缓冲。 */
export function renderPixelRatio(quality: Quality, width: number, height: number, dpr: number) {
  const ratio = Math.min(dpr, pixelRatioCap(quality))
  return quality === 'low' && width > 0 && height > 0
    ? Math.min(ratio, 1280 / Math.max(width, height), Math.sqrt(921600 / (width * height)))
    : ratio
}

/** 失焦模糊：画面上离焦点（选中的人）远的地方糊多少。默认「轻」，「电影感」是原来的强度 */
export type DepthBlur = 'off' | 'light' | 'cinema'

const BLUR_KEY = 'town-2d:hd-blur'
const BLURS: DepthBlur[] = ['off', 'light', 'cinema']

export const depthBlurLabels: Record<DepthBlur, string> = {
  off: '关',
  light: '轻',
  cinema: '电影感',
}
export const depthBlurNotes: Record<DepthBlur, string> = {
  off: '整个画面都清楚',
  light: '离焦点远的地方稍微柔一点；焦点跟着选中的人',
  cinema: '像拍微缩模型：焦点上下和远处都糊，人站在画面边上时另一半全糊',
}

export function storedDepthBlur(): DepthBlur {
  try {
    const value = localStorage.getItem(BLUR_KEY) as DepthBlur | null
    return value && BLURS.includes(value) ? value : 'light'
  } catch {
    return 'light'
  }
}

export function saveDepthBlur(level: DepthBlur) {
  try {
    localStorage.setItem(BLUR_KEY, level)
  } catch {
    // 存储不可用时只本次生效
  }
}
