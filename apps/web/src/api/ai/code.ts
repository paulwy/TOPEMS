import apiClient from '../client';
import type { ApiResponse } from '../client';

/** `POST /api/ai/code/generate` */
export interface GenerateCodeRequest {
  prompt: string;
  language?: string;
  framework?: string;
}

export interface GenerateCodeResponse {
  code: string;
  language: string;
  framework: string;
}

/** `POST /api/ai/code/explain` */
export interface ExplainCodeRequest {
  code: string;
  language?: string;
}

export interface ExplainCodeResponse {
  explanation: string;
  language: string;
  key_points: string[];
}

/** `POST /api/ai/code/fix` */
export interface FixCodeRequest {
  code: string;
  language?: string;
  issue_description?: string;
}

export interface FixCodeResponse {
  fixed_code: string;
  fixes: string[];
  explanation: string;
}

/** `POST /api/ai/code/optimize` */
export interface OptimizeCodeRequest {
  code: string;
  language?: string;
}

export interface OptimizeCodeResponse {
  optimized_code: string;
  optimizations: string[];
  before_size: number | null;
  after_size: number | null;
}

/** `POST /api/ai/code/review` */
export interface ReviewCodeRequest {
  code: string;
  language?: string;
}

export interface CodeReviewIssue {
  severity: 'critical' | 'warning' | 'info' | string;
  line: number;
  description: string;
  suggestion: string;
}

export interface ReviewCodeResponse {
  score: number;
  issues: CodeReviewIssue[];
  suggestions: string[];
}

/**
 * 代码助手。所有端点都要求后端接入了模型服务（`AI_PROVIDER` / `AI_BASE_URL` /
 * `AI_API_KEY` / `AI_MODEL` 或本地 Ollama）；未配置时后端返回 503，
 * 调用方应把 `message` 原样展示给用户，不要伪造结果。
 */
export const codeApi = {
  generateCode: async (data: GenerateCodeRequest): Promise<ApiResponse<GenerateCodeResponse>> => {
    return apiClient.ai.post('/code/generate', data);
  },

  explainCode: async (data: ExplainCodeRequest): Promise<ApiResponse<ExplainCodeResponse>> => {
    return apiClient.ai.post('/code/explain', data);
  },

  fixCodeBug: async (data: FixCodeRequest): Promise<ApiResponse<FixCodeResponse>> => {
    return apiClient.ai.post('/code/fix', data);
  },

  optimizeCode: async (data: OptimizeCodeRequest): Promise<ApiResponse<OptimizeCodeResponse>> => {
    return apiClient.ai.post('/code/optimize', data);
  },

  reviewCode: async (data: ReviewCodeRequest): Promise<ApiResponse<ReviewCodeResponse>> => {
    return apiClient.ai.post('/code/review', data);
  },
};
