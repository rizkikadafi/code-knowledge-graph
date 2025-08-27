unsigned short execute_repository_full_indexing(const char *repository_path,
                                                const char *database_path,
                                                const char *parquet_path,
                                                unsigned short threads);

unsigned short execute_repository_incremental_indexing(const char *repository_path,
                                                       const char *database_path,
                                                       const char *parquet_path,
                                                       const char *updated_files,
                                                       const char *deleted_files,
                                                       unsigned short threads);
