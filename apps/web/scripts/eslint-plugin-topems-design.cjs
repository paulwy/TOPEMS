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
 * no-tier-shadow-on-surface：任何 JSX 元素的 `sx` / `style` 里都不许直接写 `designTokens.shadows.*`。
 *
 * 第 27 轮只覆盖 `Card` / `MuiCard` / `Paper` / `IconButton` 四类面，第 28 轮放开到全部元素：
 * 剩下 47 处档位阴影全在 `Box` / `div` 上（`div` 多数走 `style` 而不是 `sx`），只守四类面等于
 * 留一条主入口。规则名保留，语义改成「凡写 boxShadow 必须写语义令牌」。
 *
 * 覆盖范围包括不在 JSX 属性里的样式对象（theme `styleOverrides`、`slotProps.paper.sx`、
 * 低代码 `default_style`）：`EnhancedExportModal` 的 `slotProps.paper.sx` 就是只查 sx/style
 * 属性时漏掉的最后一处，所以第 28 轮不再要求「必须在某个 JSX 属性里」。
 *
 * 注意 theme 层的兜底范围只有 `MuiCard.root`（`--elevation-card`）与
 * `MuiButton-contained`（`--elevation-control`）。`MuiPaper` / `MuiIconButton` **没有** boxShadow
 * 覆盖——它们的缺省阴影来自 MUI 的 `elevation` 数字档（`theme.shadows[1]` 等），删掉 `sx.boxShadow`
 * 只会回落成档位。所以这条规则的语义是「必须显式写」而不是「theme 会替你补」：
 *   - 卡片面 → `var(--elevation-card)`
 *   - 扁平面（有边框分界、影子只补厚度）→ `var(--elevation-card-flat)`
 *   - 浮在画布/表格之上的面板 → `var(--elevation-panel)`
 *   - 下拉 / 气泡 / 抽屉 / 对话框 → `--elevation-dropdown` / `-tooltip` / `-drawer` / `-dialog`
 *   - 控件（图标按钮、圆形地图控件、滑块拇指）→ `var(--elevation-control)`
 *   - 刻意平面 → `'none'`
 * 第 27 轮之前地图页同一个工具面板在 xs / sm / md / lg / xl / 2xl 之间飘，圆形控件是
 * xs / sm / md 三种，单看代码无法判断哪块是浮层、哪块是卡片。
 */
const noTierShadowOnSurface = {
  meta: {
    type: 'problem',
    docs: {
      description:
        '任何元素的 sx / style 里禁止手写档位阴影，改用 --elevation-card / -card-flat / -panel / -control 等语义令牌',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      tierOnSurface:
        '{{ tag }} 上必须显式写语义投影，不要写档位（{{ value }}）：卡片 var(--elevation-card)、扁平面 var(--elevation-card-flat)、浮层面板 var(--elevation-panel)、下拉/气泡 var(--elevation-dropdown) / -tooltip、控件 var(--elevation-control)、刻意平面 none。theme 只给 MuiCard / MuiButton 兜底，Paper / IconButton 不会自动补。',
    },
  },
  create(context) {
    const stack = [];

    /**
     * 当前 boxShadow 所属的 JSX 标签名；在普通对象字面量里（theme `styleOverrides`、
     * `slotProps.paper.sx`、低代码 `default_style`）返回 null——这些位置同样要管，只是没有标签名可报。
     */
    function enclosingTag() {
      let attr = false;
      for (let i = stack.length - 1; i >= 0; i -= 1) {
        const frame = stack[i];
        if (frame.kind === 'tag') return attr ? frame.name : null;
        if (frame.kind === 'attr') attr = true;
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
        const keyName = node.key && (node.key.name !== undefined ? node.key.name : node.key.value);
        if (keyName === 'boxShadow') {
          const tier = tierOf(node.value);
          if (tier) {
            context.report({
              node: node.value,
              messageId: 'tierOnSurface',
              data: { tag: enclosingTag() || '这个样式对象', value: 'designTokens.shadows.' + tier },
            });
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

/**
 * no-numeric-elevation：JSX 上不许用 `elevation={n}`（n ≥ 1）取 MUI 的数字档。
 *
 * 第 24~28 轮把 `boxShadow` 这条路从「写数字」收到「写语义令牌」：数字 → 档位 → 语义。
 * 但 `<Paper elevation={2}>` 完全绕过 `sx`，走的是 Paper 的 `elevation` prop → `theme.shadows[n]`，
 * 所以它是最后一条还能退回数字档的入口。存量 114 处：`{0}` 91 处（显式写「平面」，保留）、
 * `{1}` 10 处、`{2}` 6 处、`{3}`/`{4}`/`{8}` 各 1 处、三元式 3 处。
 *
 * `{0}` 有意保留：它显式声明「这块面没有影子」，比不写更明确，也避免 Paper 的默认档。
 * 判据只认能静态读出的数字字面量（含三元式/逻辑式的任一支），变量透传不报——那种情况
 * 由调用方负责，报出来只会逼人加 eslint-disable。
 */
const noNumericElevation = {
  meta: {
    type: 'problem',
    docs: {
      description: '禁止 elevation={n≥1} 取数字档，改用 sx={{ boxShadow: var(--elevation-*) }}',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      numericElevation:
        '不要用 elevation={n} 取数字档（{{ value }} 最终落到 theme.shadows[n]）：改成 sx 里写 boxShadow: var(--elevation-card / -card-flat / -panel / -control / -dropdown / -dialog)。elevation={0} 可以保留，用来显式声明「平面」。',
    },
  },
  create(context) {
    /** 返回命中的数字档（≥1），没有则 null。 */
    function firstTier(node) {
      if (!node) return null;
      switch (node.type) {
        case 'Literal':
          return typeof node.value === 'number' && node.value >= 1 ? String(node.value) : null;
        case 'ConditionalExpression':
          return firstTier(node.consequent) || firstTier(node.alternate);
        case 'LogicalExpression':
          return firstTier(node.left) || firstTier(node.right);
        case 'TSAsExpression':
        case 'TSNonNullExpression':
        case 'ParenthesizedExpression':
          return firstTier(node.expression);
        case 'UnaryExpression':
          return node.operator === '-' ? null : firstTier(node.argument);
        default:
          return null;
      }
    }

    return {
      JSXAttribute(node) {
        if (!node.name || node.name.name !== 'elevation') return;
        const value = node.value;
        if (!value || value.type !== 'JSXExpressionContainer') return;
        const tier = firstTier(value.expression);
        if (tier) {
          context.report({ node, messageId: 'numericElevation', data: { value: tier } });
        }
      },
    };
  },
};

/**
 * no-rem-keyed-font-size：不许再按 rem 字符串取「已有语义名」的字号。
 *
 * 设计系统里字号有两层：语义键（`designTokens.typography.fontSize.xs|sm|base|…`，同时产出
 * `--font-size-*`）和兼容桶 `fontSize.scale['0.875rem']`。兼容桶的键是精确 rem 值，读起来
 * 只是「14px」，看不出这一档在体系里叫 `sm`、也看不出它和 `--font-size-sm` 是同一档；
 * 第 30 轮之前全仓 626 处字号都走这个桶，语义键只占 22 处。
 *
 * 规则只锁「刻度内的值」（0.75 / 0.875 / 1 / 1.125 / 1.25 / 1.5 / 1.875 / 2.25 / 3 / 3.75rem）：
 * 这些值都有等值语义键，按 rem 取等于绕开命名。刻度外的精细值（0.7rem = 11.2px、
 * 0.65rem = 10.4px 这类密集表格/徽标用值）**放行**——它们本来就没有语义名，也只能这样写。
 */
const noRemKeyedFontSize = {
  meta: {
    type: 'problem',
    docs: {
      description:
        '禁止用 fontSize.scale[\'<刻度内 rem>\'] 取字号，改用 designTokens.typography.fontSize.<语义键>',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      remKeyed:
        "字号 {{ rem }} 已有语义键 {{ name }}（同值），不要在 fontSize.scale 里按 rem 字符串取：改用 designTokens.typography.fontSize.{{ name }}。刻度外的精细值（如 0.7rem）仍可走 scale。",
    },
  },
  create(context) {
    const SEMANTIC = {
      '0.75rem': 'xs',
      '0.875rem': 'sm',
      '1rem': 'base',
      '1.125rem': 'lg',
      '1.25rem': 'xl',
      '1.5rem': '2xl',
      '1.875rem': '3xl',
      '2.25rem': '4xl',
      '3rem': '5xl',
      '3.75rem': '6xl',
    };

    /** `designTokens.typography.fontSize.scale` 这个 MemberExpression 的判定。 */
    function isFontSizeScale(node) {
      if (!node || node.type !== 'MemberExpression') return false;
      if (node.computed) return false;
      if (!node.property || node.property.name !== 'scale') return false;
      let cur = node.object;
      const parts = [];
      while (cur && cur.type === 'MemberExpression' && !cur.computed) {
        parts.unshift(cur.property.name);
        cur = cur.object;
      }
      if (cur && cur.type === 'Identifier') parts.unshift(cur.name);
      return parts.join('.') === 'designTokens.typography.fontSize';
    }

    return {
      MemberExpression(node) {
        if (!node.computed) return;
        if (!isFontSizeScale(node.object)) return;
        const prop = node.property;
        if (!prop || prop.type !== 'Literal' || typeof prop.value !== 'string') return;
        const name = SEMANTIC[prop.value];
        if (!name) return;
        context.report({
          node,
          messageId: 'remKeyed',
          data: { rem: prop.value, name },
        });
      },
    };
  },
};

/**
 * no-duration-literal：transition 的时长必须走 `--duration-*` 令牌。
 *
 * 时长有六档：instant 0ms / fast 150ms / normal 200ms / slow 300ms / deliberate 500ms /
 * skeleton 2000ms，另有 `--duration-base` 250ms。第 31 轮前 transition 声明 230 处里
 * 214 处直接写字面量，同一类 hover 反馈在不同组件分别写 0.15s / 0.2s / 0.3s，快慢全靠
 * 抄；这轮把刻度内 224 个字面量换成等值令牌（0.15s/150ms→fast、0.2s/200ms→normal、
 * 0.25s→base、0.3s/300ms→slow、0.5s→deliberate），视觉零变化。
 *
 * 刻度外的值（0.1s 100ms、0.4s 400ms、0.6s 600ms）没有对应档，继续放行；`0.01ms` 是
 * `prefers-reduced-motion` 里把过渡压到不可感知的惯用手法，也放行。
 */
const noDurationLiteral = {
  meta: {
    type: 'problem',
    docs: {
      description:
        '禁止在 transition / transitionDuration 里硬编码时长，改用 var(--duration-*) 令牌',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      durationLiteral:
        "transition 时长 {{ value }} 是硬编码：刻度内请改用 var(--duration-fast) 150ms / var(--duration-normal) 200ms / var(--duration-base) 250ms / var(--duration-slow) 300ms / var(--duration-deliberate) 500ms。刻度外的 0.1s / 0.4s / 0.6s 与 prefers-reduced-motion 的 0.01ms 放行。",
    },
  },
  create(context) {
    const PROPS = new Set(['transition', 'transitionDuration']);
    const ALLOW = new Set(['0.1s', '0.4s', '0.6s', '0.01ms']);
    const DUR = /(?:^|[^\w.-])(\d*\.?\d+)(ms|s)\b/g;

    function keyName(key) {
      if (!key) return null;
      if (key.type === 'Identifier') return key.name;
      if (key.type === 'Literal' && typeof key.value === 'string') return key.value;
      return null;
    }

    /** 静态字符串取值：字面量或「无插值」模板字符串；其余（含插值的模板/变量）不做判定。 */
    function staticString(node) {
      if (!node) return null;
      if (node.type === 'Literal' && typeof node.value === 'string') return node.value;
      if (node.type === 'TemplateLiteral' && node.expressions.length === 0 && node.quasis.length === 1) {
        return node.quasis[0].value.cooked;
      }
      return null;
    }

    return {
      Property(node) {
        if (!PROPS.has(keyName(node.key))) return;
        const value = node.value;
        const raw = staticString(value);
        if (raw === null) return;
        DUR.lastIndex = 0;
        let m;
        while ((m = DUR.exec(raw)) !== null) {
          const lit = m[1] + m[2];
          if (ALLOW.has(lit)) continue;
          context.report({
            node: value,
            messageId: 'durationLiteral',
            data: { value: lit },
          });
        }
      },
    };
  },
};


/**
 * no-text-font-size：字号令牌统一用 `--type-*`，`--text-*` 只留给前景色。
 *
 * 第 36 轮之前字号叫 `--text-xs|sm|base|compact|md|lg|xl|2xl|3xl|4xl`（10 个名字），与前景色
 * `--text-primary|secondary|tertiary|disabled|inverse|on-accent*`（7 个名字）共用前缀：同一份
 * CSS 里 `var(--text-sm)` 和 `var(--text-tertiary)` 并排出现，看不出一个是字号、一个是颜色。
 * 本轮把字号侧 361 处（89 文件）等值改名为 `--type-*`，颜色侧 520 处引用未动。
 *
 * 规则只看静态字符串（字面量 + 模板准字面量），变量拼接不做判定；报的是旧名字，提示改成
 * `--type-<同名>`。
 */
const noTextFontSize = {
  meta: {
    type: 'problem',
    docs: {
      description: '字号令牌用 --type-*，--text-* 只留给前景色',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      textFontSize:
        '字号令牌已改名为 --type-{{ name }}（第 36 轮）：--text-* 现在只表示前景色（primary / secondary / tertiary / disabled / inverse / on-accent*）。',
    },
  },
  create(context) {
    const OLD = /--text-(xs|sm|base|compact|md|lg|xl|2xl|3xl|4xl)(?![\w-])/g;

    function scan(node, raw) {
      if (!raw) return;
      OLD.lastIndex = 0;
      let m;
      while ((m = OLD.exec(raw)) !== null) {
        context.report({ node, messageId: 'textFontSize', data: { name: m[1] } });
      }
    }

    return {
      Literal(node) {
        if (typeof node.value === 'string') scan(node, node.value);
      },
      TemplateElement(node) {
        const cooked = node.value && node.value.cooked;
        const raw = node.value && node.value.raw;
        scan(node, cooked || raw || '');
      },
    };
  },
};


/**
 * no-rem-font-size-literal：字号值不许直接写 rem 字面量。
 *
 * 第 30 轮把刻度内 626 处 `scale['x.xxrem']` 换成语义键、第 36 轮把 CSS 侧 `--text-*` 改名
 * `--type-*`，但 `fontSize: '0.75rem'` 这种「绕过令牌直接写字面量」的写法一直没被拦。
 * 第 37 轮取证：业务代码里剩 7 处（全在 stories），`packages/tokens/src/tokens.ts` 的
 * MUI 变体定义里另有 12 处（h1..overline 各写一遍）。
 *
 * 规则只判 Property 的 key 为 `fontSize`、值为静态 rem 字符串（字面量或无插值模板）。
 * `fontSize: 14`（数字）、`fontSize: FONT_SIZE.sm`、`fontSize: 'var(--type-sm)'` 都不报。
 */
const noRemFontSizeLiteral = {
  meta: {
    type: 'problem',
    docs: {
      description:
        '禁止 fontSize 直接写 rem 字面量，改用 designTokens.typography.fontSize.<语义键> 或 .scale[<值>]',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      remLiteral:
        "字号 {{ value }} 是 rem 字面量：刻度内用 designTokens.typography.fontSize.<语义键>（xs/sm/base/lg/xl/2xl/3xl/4xl/5xl/6xl），刻度外用 designTokens.typography.fontSize.scale['{{ value }}']。字面量只允许出现在 packages/tokens/src/tokens.ts 的 FONT_SIZE 定义里。",
    },
  },
  create(context) {
    const REM = /^\d*\.?\d+rem$/;

    function keyName(key) {
      if (!key) return null;
      if (key.type === 'Identifier') return key.name;
      if (key.type === 'Literal' && typeof key.value === 'string') return key.value;
      return null;
    }

    function staticString(node) {
      if (!node) return null;
      if (node.type === 'Literal' && typeof node.value === 'string') return node.value;
      if (node.type === 'TemplateLiteral' && node.expressions.length === 0 && node.quasis.length === 1) {
        return node.quasis[0].value.cooked;
      }
      return null;
    }

    return {
      Property(node) {
        if (keyName(node.key) !== 'fontSize') return;
        const raw = staticString(node.value);
        if (raw === null) return;
        const v = raw.trim();
        if (!REM.test(v)) return;
        context.report({ node: node.value, messageId: 'remLiteral', data: { value: v } });
      },
    };
  },
};


/**
 * no-numeric-font-size：有令牌的 px 字号不要再写数字。
 *
 * 第 38 轮把 `sx` / `style` 里 917 处等值 px 字号换成 `designTokens.typography.fontSize.*`
 * 与 `var(--type-xs)`（11px）；剩下 106 处数字分两类：recharts 的 `tick` / `label`
 * 必须是 number（28 处），以及没有对应档位的细值（10 / 15 / 22 / 26 / 28 / 40 / 64 / 9 / 12.5，78 处）。
 *
 * 规则只对「已有令牌等值」的数字判红（12/13/14/16/18/20/24/32/36/48），
 * 并且跳过 recharts 的 `tick={{...}}` / `label={{...}}` 对象内部 —— 那里是图表库的类型要求。
 */
const noNumericFontSize = {
  meta: {
    type: 'problem',
    docs: {
      description:
        'fontSize 的 px 数字若已有令牌等值，改用 designTokens.typography.fontSize.* 或 var(--type-*)',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      numericFontSize:
        'fontSize: {{ value }} 已有等值令牌 {{ token }}：sx / style 里请改用令牌（recharts 的 tick / label 内部不受此规则约束）。',
    },
  },
  create(context) {
    const VALUE_TOKEN = {
      12: 'designTokens.typography.fontSize.xs（12px）',
      13: "designTokens.typography.fontSize.scale['0.8125rem']（13px）",
      14: 'designTokens.typography.fontSize.sm（14px）',
      16: 'designTokens.typography.fontSize.base（16px）',
      18: 'designTokens.typography.fontSize.lg（18px）',
      20: 'designTokens.typography.fontSize.xl（20px）',
      24: "designTokens.typography.fontSize['2xl']（24px）",
      32: "designTokens.typography.fontSize.scale['2rem']（32px）",
      36: "designTokens.typography.fontSize['4xl']（36px）",
      48: "designTokens.typography.fontSize['5xl']（48px）",
    };
    const CHART_KEYS = new Set(['tick', 'label', 'ticks', 'tickProps']);

    function keyName(key) {
      if (!key) return null;
      if (key.type === 'Identifier') return key.name;
      if (key.type === 'Literal' && typeof key.value === 'string') return key.value;
      return null;
    }

    /**
     * 向上找：这个 fontSize 是否落在 tick / label 这类图表配置对象里。
     * 两种写法都要认：对象字面量 `{ label: {...} }` 走 Property，
     * JSX 属性 `<YAxis tick={{...}} />` 走 JSXAttribute。
     */
    function insideChartConfig(node) {
      let cur = node.parent;
      let depth = 0;
      while (cur && depth < 6) {
        if (cur.type === 'Property' && CHART_KEYS.has(keyName(cur.key))) return true;
        if (
          cur.type === 'JSXAttribute' &&
          cur.name &&
          cur.name.type === 'JSXIdentifier' &&
          CHART_KEYS.has(cur.name.name)
        ) {
          return true;
        }
        cur = cur.parent;
        depth += 1;
      }
      return false;
    }

    return {
      Property(node) {
        if (keyName(node.key) !== 'fontSize') return;
        const v = node.value;
        if (!v || v.type !== 'Literal' || typeof v.value !== 'number') return;
        const token = VALUE_TOKEN[v.value];
        if (!token) return;
        if (insideChartConfig(node)) return;
        context.report({
          node: v,
          messageId: 'numericFontSize',
          data: { value: String(v.value), token },
        });
      },
    };
  },
};


/**
 * no-legacy-font-weight-var：字重令牌只认 --font-weight-*。
 *
 * 第 39 轮把 `var(--font-medium)` 这类旧名（108 处 / 49 文件）等值改名成
 * `var(--font-weight-medium)`：`--font-*` 这个前缀此前同时承担字族（`--font-ui` /
 * `--font-brand` / `--font-mono`）、字重（`--font-medium`）与字号（`--font-size-*`）三种含义，
 * 与第 36 轮 `--text-*` 的歧义同构。generated-tokens.css 早已产出 `--font-weight-*`，
 * 业务侧却一直在用旧名 —— 本规则把「旧名还能用」这条路封掉。
 */
const noLegacyFontWeightVar = {
  meta: {
    type: 'problem',
    docs: {
      description: '字重令牌用 --font-weight-*，不要再写 --font-normal/medium/semibold/bold',
      category: 'Design System',
      recommended: true,
    },
    fixable: null,
    schema: [],
    messages: {
      legacyFontWeightVar:
        '--font-{{ name }} 是旧名（第 39 轮已改名）：字重用 --font-weight-{{ name }}，--font-* 前缀只留给字族（ui / brand / mono）。',
    },
  },
  create(context) {
    const OLD = /--font-(normal|medium|semibold|bold)(?![\w-])/g;

    function scan(node, raw) {
      if (!raw) return;
      OLD.lastIndex = 0;
      let m;
      while ((m = OLD.exec(raw)) !== null) {
        context.report({ node, messageId: 'legacyFontWeightVar', data: { name: m[1] } });
      }
    }

    return {
      Literal(node) {
        if (typeof node.value === 'string') scan(node, node.value);
      },
      TemplateElement(node) {
        const cooked = node.value && node.value.cooked;
        const raw = node.value && node.value.raw;
        scan(node, cooked || raw || '');
      },
    };
  },
};

module.exports = {
  rules: {
    'no-numeric-shadow': noNumericShadow,
    'no-tier-shadow-hover': noTierShadowHover,
    'no-tier-shadow-on-surface': noTierShadowOnSurface,
    'no-numeric-elevation': noNumericElevation,
    'no-rem-keyed-font-size': noRemKeyedFontSize,
    'no-duration-literal': noDurationLiteral,
    'no-text-font-size': noTextFontSize,
    'no-rem-font-size-literal': noRemFontSizeLiteral,
    'no-numeric-font-size': noNumericFontSize,
    'no-legacy-font-weight-var': noLegacyFontWeightVar,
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
        'topems-design/no-numeric-elevation': 'error',
        'topems-design/no-rem-keyed-font-size': 'error',
        'topems-design/no-duration-literal': 'error',
        'topems-design/no-text-font-size': 'error',
        'topems-design/no-rem-font-size-literal': 'error',
        'topems-design/no-numeric-font-size': 'error',
        'topems-design/no-legacy-font-weight-var': 'error',
      },
    },
  },
};
