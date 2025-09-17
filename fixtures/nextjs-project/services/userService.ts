import { apiClient, ApiResponse } from '../lib/utils/api';

export interface User {
  id: number;
  name: string;
  email: string;
  createdAt?: string;
  updatedAt?: string;
}

export interface CreateUserRequest {
  name: string;
  email: string;
}

export interface UpdateUserRequest {
  name?: string;
  email?: string;
}

export class UserService {
  private readonly baseUrl = '/users';

  async getAllUsers(): Promise<ApiResponse<{ users: User[] }>> {
    return apiClient.get(this.baseUrl);
  }

  async getUserById(id: number): Promise<ApiResponse<{ user: User }>> {
    return apiClient.get(`${this.baseUrl}/${id}`);
  }

  async createUser(userData: CreateUserRequest): Promise<ApiResponse<{ user: User }>> {
    return apiClient.post(this.baseUrl, userData);
  }

  async updateUser(id: number, userData: UpdateUserRequest): Promise<ApiResponse<{ user: User }>> {
    return apiClient.put(`${this.baseUrl}/${id}`, userData);
  }

  async deleteUser(id: number): Promise<ApiResponse<{ user: User }>> {
    return apiClient.delete(`${this.baseUrl}/${id}`);
  }

  async searchUsers(query: string): Promise<ApiResponse<{ users: User[] }>> {
    return apiClient.get(`${this.baseUrl}?search=${encodeURIComponent(query)}`);
  }

  validateUserData(userData: CreateUserRequest | UpdateUserRequest): string[] {
    const errors: string[] = [];

    if ('name' in userData && userData.name !== undefined) {
      if (!userData.name || userData.name.trim().length < 2) {
        errors.push('Name must be at least 2 characters long');
      }
    }

    if ('email' in userData && userData.email !== undefined) {
      if (!userData.email || !this.isValidEmail(userData.email)) {
        errors.push('Please provide a valid email address');
      }
    }

    return errors;
  }

  private isValidEmail(email: string): boolean {
    const emailRegex = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
    return emailRegex.test(email);
  }
}

export const userService = new UserService();

export function createUserEndpoints() {
  return {
    list: () => userService.getAllUsers(),
    get: (id: number) => userService.getUserById(id),
    create: (data: CreateUserRequest) => userService.createUser(data),
    update: (id: number, data: UpdateUserRequest) => userService.updateUser(id, data),
    delete: (id: number) => userService.deleteUser(id),
    search: (query: string) => userService.searchUsers(query),
  };
}
