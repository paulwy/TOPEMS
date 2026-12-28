/**
 * TOPEMS Design System ESLint Plugin
 *
 * 检测硬编码的颜色和间距值，引导使用 design tokens。
 *
 * 规则:
 * - no-hardcoded-colors: 禁止硬编码颜色值（#fff, rgb(), 颜色名等）
 * - no-hardcoded-spacing: 禁止硬编码间距值（优先使用 theme spacing）
 * - no-numeric-shadow: 禁止 boxShadow 数字阶梯，统一走 --elevation-* 令牌
 */

'use strict';

const COLOR_REGEX = /^#([0-9a-fA-F]{3,8})$/;
const RGB_REGEX = /^(rgb|rgba|hsl|hsla)\(/i;
const NAMED_COLORS = new Set([
  'red', 'blue', 'green', 'yellow', 'purple', 'orange', 'pink', 'cyan',
  'magenta', 'lime', 'teal', 'indigo', 'violet', 'brown', 'gray', 'grey',
  'black', 'white', 'silver', 'gold', 'navy', 'maroon', 'olive', 'aqua',
]);

function isHardcodedColor(value) {
  if (typeof value !== 'string') return false;
  const v = value.trim();
  if (!v) return false;

  if (COLOR_REGEX.test(v)) return true;
  if (RGB_REGEX.test(v)) return true;
  if (NAMED_COLORS.has(v.toLowerCase())) return true;

  return false;
}

function isLikelySpacingValue(value) {
  if (typeof value !== 'string') return false;
  const v = value.trim();
  if (!/^\d+(\.\d+)?px$/.test(v)) return false;
  const num = parseFloat(v);
  return [4, 8, 12, 16, 20, 24, 32, 40, 48, 56, 64].includes(num);
}

const noHardcodedColors = {
  meta: {
    type: 'suggestion',
    docs: {
      description: '禁止硬编码颜色值，使用 theme tokens 代替',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      hardcodedColor: '硬编码颜色 "{{ value }}"，请使用 theme palette tokens 代替（如 theme.palette.primary.main）',
    },
  },
  create(context) {
    function checkColorValue(node, value, propName) {
      if (!isHardcodedColor(value)) return;

      context.report({
        node,
        messageId: 'hardcodedColor',
        data: { value },
      });
    }

    function isColorProperty(propName) {
      if (!propName || typeof propName !== 'string') return false;
      const name = propName.toLowerCase();
      return name.includes('color') || name.includes('bgcolor') ||
             name.includes('background') || name.includes('bordercolor') ||
             name.includes('fill') || name.includes('stroke');
    }

    return {
      // 检测 sx prop 中的对象表达式
      JSXAttribute(node) {
        if (node.name.name !== 'sx' || !node.value || node.value.type !== 'JSXExpressionContainer') return;
        const expr = node.value.expression;
        if (expr.type !== 'ObjectExpression') return;

        for (const prop of expr.properties) {
          if (prop.type !== 'Property') continue;
          const keyName = prop.key?.name || prop.key?.value;
          if (!isColorProperty(keyName)) continue;

          if (prop.value.type === 'Literal' && typeof prop.value.value === 'string') {
            checkColorValue(prop.value, prop.value.value, keyName);
          } else if (prop.value.type === 'TemplateLiteral' && prop.value.expressions.length === 0) {
            const raw = prop.value.quasis[0].value.raw;
            checkColorValue(prop.value, raw, keyName);
          }
        }
      },

      // 检测 style 对象中的颜色值
      Property(node) {
        if (!node.key || !node.value) return;
        const keyName = node.key.name || node.key.value;
        if (!isColorProperty(keyName)) return;
        if (node.value.type !== 'Literal' || typeof node.value.value !== 'string') return;

        checkColorValue(node.value, node.value.value, keyName);
      },
    };
  },
};

// 仅拦截十六进制色值（#rgb / #rrggbb / #rrggbbaa），不连坐 rgb()/hsl()/命名色，
// 用于 L14 第0批「禁新增硬编码 hex」门禁；历史 rgb/命名色不在本规则范围。
const HEX_COLOR_REGEX = /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/;

function isHexColor(value) {
  return typeof value === 'string' && HEX_COLOR_REGEX.test(value.trim());
}

function colorPropertyNames(keyName) {
  const name = String(keyName || '').toLowerCase();
  return (
    name.includes('color') ||
    name.includes('bgcolor') ||
    name.includes('background') ||
    name.includes('bordercolor') ||
    name === 'fill' ||
    name === 'stroke'
  );
}

const noHardcodedHex = {
  meta: {
    type: 'suggestion',
    docs: {
      description: '禁止新增硬编码十六进制色值(#hex)，使用 design tokens / theme palette 代替',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      hardcodedHex: '硬编码十六进制色值 "{{ value }}"，请使用 design token（var(--*)）或 theme palette 代替，不要新增 #hex',
    },
  },
  create(context) {
    function reportHex(node, value) {
      if (!isHexColor(value)) return;
      context.report({ node, messageId: 'hardcodedHex', data: { value } });
    }

    return {
      // sx={{ }} 对象内的颜色键
      JSXAttribute(node) {
        if (node.name.name !== 'sx' || !node.value || node.value.type !== 'JSXExpressionContainer') return;
        const expr = node.value.expression;
        if (expr.type !== 'ObjectExpression') return;
        for (const prop of expr.properties) {
          if (prop.type !== 'Property') continue;
          const keyName = prop.key?.name || prop.key?.value;
          if (!colorPropertyNames(keyName)) continue;
          if (prop.value.type === 'Literal' && typeof prop.value.value === 'string') {
            reportHex(prop.value, prop.value.value);
          } else if (prop.value.type === 'TemplateLiteral' && prop.value.expressions.length === 0) {
            reportHex(prop.value, prop.value.quasis[0].value.raw);
          }
        }
      },

      // 任意 style 对象 / 普通对象里颜色键的 hex 字面量
      Property(node) {
        if (!node.key || !node.value) return;
        const keyName = node.key.name || node.key.value;
        if (!colorPropertyNames(keyName)) return;
        if (node.value.type === 'Literal' && typeof node.value.value === 'string') {
          reportHex(node.value, node.value.value);
        } else if (node.value.type === 'TemplateLiteral' && node.value.expressions.length === 0) {
          reportHex(node.value, node.value.quasis[0].value.raw);
        }
      },
    };
  },
};

const noHardcodedSpacing = {
  meta: {
    type: 'suggestion',
    docs: {
      description: '禁止硬编码间距值，使用 theme spacing 代替',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      hardcodedSpacing: '硬编码间距 "{{ value }}"，请使用 theme.spacing() 代替',
    },
  },
  create(context) {
    function checkSpacingValue(node, value, propName) {
      if (!isLikelySpacingValue(value)) return;

      context.report({
        node,
        messageId: 'hardcodedSpacing',
        data: { value },
      });
    }

    function isSpacingProperty(propName) {
      if (!propName) return false;
      const name = propName.toLowerCase();
      return ['margin', 'padding', 'gap', 'm', 'p'].includes(name) ||
             name.startsWith('margin') || name.startsWith('padding') ||
             name === 'mt' || name === 'mb' || name === 'ml' || name === 'mr' ||
             name === 'mx' || name === 'my' ||
             name === 'pt' || name === 'pb' || name === 'pl' || name === 'pr' ||
             name === 'px' || name === 'py';
    }

    return {
      JSXAttribute(node) {
        if (node.name.name !== 'sx' || !node.value || node.value.type !== 'JSXExpressionContainer') return;
        const expr = node.value.expression;
        if (expr.type !== 'ObjectExpression') return;

        for (const prop of expr.properties) {
          if (prop.type !== 'Property') continue;
          const keyName = prop.key?.name || prop.key?.value;
          if (!isSpacingProperty(keyName)) continue;

          if (prop.value.type === 'Literal' && typeof prop.value.value === 'string') {
            checkSpacingValue(prop.value, prop.value.value, keyName);
          }
        }
      },
    };
  },
};

/**
 * no-numeric-shadow：禁止用 MUI 的 shadow 数字阶梯（boxShadow: 1..24、theme.shadows[n]）。
 *
 * 为什么要管：theme.shadows 是 0..24 的下标数组，数字本身不表达层级语义——
 * 同一张卡片写 1 / 2 / 3 只是「亮一点暗一点」，读代码的人无法判断该用哪档，
 * 换主题时也无从统一。阴影一律走 designTokens.shadows.*（背后是 --elevation-*
 * 亮/暗两套令牌）；要表达层级时用语义令牌 --elevation-card / -card-hover / -dialog。
 */
const noNumericShadow = {
  meta: {
    type: 'problem',
    docs: {
      description: '禁止用 MUI 数字阶梯写阴影，统一走 --elevation-* 令牌',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      numericShadow:
        'boxShadow 用了 MUI 数字阶梯 {{ value }}，请改用 designTokens.shadows.*（--elevation-* 令牌）；层级语义用 --elevation-card / -card-hover / -dialog。',
      numericShadowIndex:
        'theme.shadows[{{ value }}] 是按数字下标取阴影，请改用 designTokens.shadows.*。',
    },
  },
  create(context) {
    // 只判「阴影值本身就是数字」：数字出现在 alpha() 或模板字符串的 rgba 分量里都不算
    //（那是颜色透明度，不是 MUI 的 shadow 阶梯下标）。
    function walkShadowValue(node, out) {
      if (!node) return out;
      switch (node.type) {
        case 'ConditionalExpression':
          walkShadowValue(node.consequent, out);
          walkShadowValue(node.alternate, out);
          break;
        case 'LogicalExpression':
          walkShadowValue(node.left, out);
          walkShadowValue(node.right, out);
          break;
        case 'TSAsExpression':
        case 'TSNonNullExpression':
        case 'ParenthesizedExpression':
          walkShadowValue(node.expression, out);
          break;
        case 'ChainExpression':
          walkShadowValue(node.expression, out);
          break;
        case 'Literal':
          if (typeof node.value === 'number') out.push(node);
          break;
        default:
          break;
      }
      return out;
    }

    return {
      Property(node) {
        const keyName = node.key && (node.key.name !== undefined ? node.key.name : node.key.value);
        if (keyName !== 'boxShadow') return;
        for (const literal of walkShadowValue(node.value, [])) {
          context.report({
            node: literal,
            messageId: 'numericShadow',
            data: { value: String(literal.value) },
          });
        }
      },
      MemberExpression(node) {
        if (!node.computed) return;
        const object = node.object;
        if (!object || object.type !== 'MemberExpression') return;
        const propertyName = object.property && object.property.name;
        if (propertyName !== 'shadows') return;
        if (node.property.type === 'Literal' && typeof node.property.value === 'number') {
          context.report({
            node,
            messageId: 'numericShadowIndex',
            data: { value: String(node.property.value) },
          });
        }
      },
    };
  },
};


/**
 * no-tier-shadow-hover：悬停态里不要再按「档位」取阴影
 * （designTokens.shadows.xs / sm / md / lg / 2xl ...），统一用语义令牌
 * var(--elevation-card-hover)。
 *
 * 为什么要管：悬停表达的是同一个语义——「可交互表面被抬起来」——但全仓曾同时
 * 出现 xs / sm / md / lg / 2xl 五种取法：FileCard、ProjectTemplateCard 用 2xl
 * （25px 偏移 50px 模糊的巨影），MonitorAlertsPage 只给 sm，同一套 UI 看起来像
 * 两种交互强度。档位令牌本身没错，错的是让每个页面自行决定「抬多高」。
 */
const noTierShadowHover = {
  meta: {
    type: 'problem',
    docs: {
      description: '悬停态阴影统一走 --elevation-card-hover，不再按档位令牌取值',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      tierHoverShadow:
        '悬停态不要按档位取阴影（{{ value }}），统一用 var(--elevation-card-hover)；静态卡片用 var(--elevation-card)。',
    },
  },
  create(context) {
    const stack = [];

    function insideHover() {
      return stack.some(
        (frame) =>
          frame.type === 'Property' &&
          typeof frame.keyName === 'string' &&
          /hover/i.test(frame.keyName)
      );
    }

    function tierOf(node) {
      if (!node) return null;
      switch (node.type) {
        case 'ConditionalExpression':
          return tierOf(node.consequent) || tierOf(node.alternate);
        case 'LogicalExpression':
          return tierOf(node.left) || tierOf(node.right);
        case 'TSAsExpression':
        case 'TSNonNullExpression':
        case 'ParenthesizedExpression':
          return tierOf(node.expression);
        case 'MemberExpression': {
          const obj = node.object;
          if (!obj || obj.type !== 'MemberExpression') return null;
          if (!obj.property || obj.property.name !== 'shadows') return null;
          if (node.computed) {
            return node.property && node.property.type === 'Literal'
              ? String(node.property.value)
              : null;
          }
          return node.property && node.property.name;
        }
        default:
          return null;
      }
    }

    return {
      Property(node) {
        const keyName = node.computed
          ? null
          : node.key && (node.key.name !== undefined ? node.key.name : node.key.value);

        if (keyName === 'boxShadow' && insideHover()) {
          const tier = tierOf(node.value);
          if (tier) {
            context.report({
              node: node.value,
              messageId: 'tierHoverShadow',
              data: { value: 'designTokens.shadows.' + tier },
            });
          }
        }

        stack.push({ type: 'Property', keyName: typeof keyName === 'string' ? keyName : null });
      },
      'Property:exit'() {
        stack.pop();
      },
    };
  },
};


/**
 * no-tier-shadow-on-surface：在「面」和「控件」元素上必须显式写语义投影，不许写档位。
 *
 * 名单：`Card` / `MuiCard` / `Paper` / `IconButton`。
 *
 * 注意 theme 层的兜底范围只有两处：`MuiCard.root` = `var(--elevation-card)`、
 * `MuiButton-contained` = `var(--elevation-control)`。`MuiPaper` 与 `MuiIconButton`
 * **没有** boxShadow 覆盖——它们的缺省阴影来自 MUI 的 `elevation` 数字档
 * （`theme.shadows[1]` 等），也就是说删掉 `sx.boxShadow` 并不会得到语义投影，只会回落成档位。
 * 所以这条规则的语义是「必须显式写」而不是「theme 会替你补」：
 *   - 卡片面 → `var(--elevation-card)`
 *   - 浮在画布/表格之上的面板 → `var(--elevation-panel)`
 *   - 图标按钮 → `var(--elevation-control)`
 *   - 刻意平面 → `'none'`（靠边框分界）
 * 第 27 轮之前地图页同一个工具面板在 xs / sm / md / lg / xl / 2xl 之间飘，圆形控件是
 * xs / sm / md 三种，单看代码无法判断哪块是浮层、哪块是卡片。
 */
const noTierShadowOnSurface = {
  meta: {
    type: 'problem',
    docs: {
      description: '卡片/面板/图标按钮上禁止手写档位阴影，改用 --elevation-card / -panel / -control',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      tierOnSurface:
        '{{ tag }} 上必须显式写语义投影，不要写档位（{{ value }}）：卡片面 var(--elevation-card)、浮层面板 var(--elevation-panel)、图标按钮 var(--elevation-control)、刻意平面 \'none\'。theme 只给 MuiCard / MuiButton 兜底，Paper / IconButton 不会自动补。',
    },
  },
  create(context) {
    const SURFACES = new Set(['Card', 'MuiCard', 'Paper', 'IconButton']);
    const stack = [];

    function surfaceTag() {
      for (let i = stack.length - 1; i >= 0; i -= 1) {
        const frame = stack[i];
        if (frame.kind === 'attr' && frame.name !== 'sx') return null;
        if (frame.kind === 'tag') return frame.name;
      }
      return null;
    }

    function tierOf(node) {
      if (!node) return null;
      switch (node.type) {
        case 'ConditionalExpression':
          return tierOf(node.consequent) || tierOf(node.alternate);
        case 'LogicalExpression':
          return tierOf(node.left) || tierOf(node.right);
        case 'TSAsExpression':
        case 'TSNonNullExpression':
        case 'ParenthesizedExpression':
          return tierOf(node.expression);
        case 'MemberExpression': {
          const obj = node.object;
          if (!obj || obj.type !== 'MemberExpression') return null;
          if (!obj.property || obj.property.name !== 'shadows') return null;
          if (node.computed) {
            return node.property && node.property.type === 'Literal'
              ? String(node.property.value)
              : null;
          }
          return node.property && node.property.name;
        }
        default:
          return null;
      }
    }

    return {
      JSXOpeningElement(node) {
        const name = node.name && (node.name.name || (node.name.property && node.name.property.name));
        stack.push({ kind: 'tag', name: typeof name === 'string' ? name : null });
      },
      'JSXOpeningElement:exit'() {
        stack.pop();
      },
      JSXAttribute(node) {
        const name = node.name && node.name.name;
        stack.push({ kind: 'attr', name });
      },
      'JSXAttribute:exit'() {
        stack.pop();
      },
      Property(node) {
        const keyName = node.computed
          ? null
          : node.key && (node.key.name !== undefined ? node.key.name : node.key.value);
        if (keyName === 'boxShadow') {
          const tag = surfaceTag();
          if (tag && SURFACES.has(tag)) {
            const tier = tierOf(node.value);
            if (tier) {
              context.report({
                node: node.value,
                messageId: 'tierOnSurface',
                data: { tag, value: 'designTokens.shadows.' + tier },
              });
            }
          }
        }
        stack.push({ kind: 'prop' });
      },
      'Property:exit'() {
        stack.pop();
      },
    };
  },
};

module.exports = {
  rules: {
    'no-numeric-shadow': noNumericShadow,
    'no-tier-shadow-hover': noTierShadowHover,
    'no-tier-shadow-on-surface': noTierShadowOnSurface,
    'no-hardcoded-colors': noHardcodedColors,
    'no-hardcoded-hex': noHardcodedHex,
    'no-hardcoded-spacing': noHardcodedSpacing,
  },
  configs: {
    recommended: {
      plugins: ['topems-design'],
      rules: {
        'topems-design/no-hardcoded-colors': 'warn',
        'topems-design/no-hardcoded-spacing': 'warn',
        'topems-design/no-numeric-shadow': 'error',
        'topems-design/no-tier-shadow-hover': 'error',
        'topems-design/no-tier-shadow-on-surface': 'error',
      },
    },
  },
};
