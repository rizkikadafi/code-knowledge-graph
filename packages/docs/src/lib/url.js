const projectPath = 'rust/knowledge-graph';
const repoUrl = `https://gitlab-org.gitlab.io/${projectPath}/`;

/**
 * Provides a compatible base url for the docs site to be deployed to GitLab Pages.
 * 
 * The `PAGES_PREFIX` environment variable is set by the GitLab Pages to the branch name.
 * 
 * Use this when creating any custom components that need to link to other pages.
 */
export const getBaseUrl = () => {
  if (import.meta.env.CI) {
    return import.meta.env.PAGES_PREFIX ? `/${projectPath}/${import.meta.env.PAGES_PREFIX}/` : `/${projectPath}/`;
  }
  return '/';
};

/**
 * Provides a compatible site url for the docs site to be deployed to GitLab Pages.
 * 
 * The `PAGES_PREFIX` environment variable is set by the GitLab Pages to the branch name.
 */
export const getSiteUrl = () => {
  if (import.meta.env.CI) {
    return import.meta.env.PAGES_PREFIX ? `${repoUrl}${import.meta.env.PAGES_PREFIX}/` : repoUrl;
  }
  return undefined;
};
