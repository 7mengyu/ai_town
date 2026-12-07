import type { ProviderPreset } from '../providers'
export function providerTemplate(preset: ProviderPreset) {
  return `
    <label class="prov-field">服务地址
      <input id="p-url-${preset.id}" class="p-url" spellcheck="false">
    </label>
    <label class="prov-field">API 密钥
      <input id="p-key-${preset.id}" class="p-key" type="password" spellcheck="false" autocomplete="off">
    </label>
    <div class="prov-field">
      <label for="p-model-${preset.id}">模型名</label>
      <div class="p-model-picker"></div>
    </div>
    <button type="button" class="p-test">测试连接</button>
    <p class="hint p-model-hint">填好地址和密钥后获取可用模型列表，再选择模型。</p>
    <div class="form-status p-test-status"></div>`
}
