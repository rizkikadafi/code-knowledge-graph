export const getBaseUrl = () => {
  if (import.meta.env.CI) {
    return import.meta.env.PAGES_PREFIX ? `/rust/knowledge-graph/${import.meta.env.PAGES_PREFIX}/` : '/rust/knowledge-graph/';
  }
  return '/';
};

export const getSiteUrl = () => {
  if (import.meta.env.CI) {
    return import.meta.env.PAGES_PREFIX ? `https://gitlab-org.gitlab.io/rust/knowledge-graph/${import.meta.env.PAGES_PREFIX}/` : 'https://gitlab-org.gitlab.io/rust/knowledge-graph/';
  }
  return undefined;
};
