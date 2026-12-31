// Narrow C ABI for the same libzim 9.8.2 used by the original reader.
// All C++ allocations stay on this side. Rust serializes access.
#include <zim/archive.h>
#include <zim/item.h>
#include <zim/search.h>
#include <zim/suggestion.h>
#include <memory>
#include <cstdio>
#include <string>
using std::string;
using Emit = void(*)(void*,int,const char*,const char*,size_t);
static zim::Archive& open_book(const char* file) {
    // Never cleaned up at exit. The library's own cache can be gone by then,
    // and closing a book without it does not end.
    static auto& book=*new std::unique_ptr<zim::Archive>;
    static string current;
    if (!book || current!=file) {
        zim::OpenConfig opts;
        opts.preloadDirentRanges(64);
        auto next=std::make_unique<zim::Archive>(file,opts);
        current=file;
        book.swap(next);
    }
    return *book;
}
extern "C" int vault_read(const char* file, const char* path, int op, void* ctx, Emit emit) noexcept {
    try {
        auto& book=open_book(file);
        if(op){
            emit(ctx,0,book.hasTitleIndex()?"1":"0",book.hasFulltextIndex()?"1":"0",book.getArticleCount());
            if (!*path) return 0;
            if(op==3){
                const auto offset=std::stoul(path);
                const auto count=book.getArticleCount();
                for (unsigned long i=offset; i<count && i-offset<4; ++i){
                    const auto entry=book.getEntryByTitle(static_cast<zim::entry_index_type>(i));
                    const auto title=entry.getTitle(), key=entry.getPath();
                    emit(ctx,1,title.c_str(),key.data(),key.size());
                }
                return 0;
            }
            if(op==1 && book.hasTitleIndex()){
                zim::SuggestionSearcher searcher(book);
                auto search=searcher.suggest(path);
                auto matches=search.getResults(0,20);
                for(auto i=matches.begin();i!=matches.end();++i) {
                    auto p=(*i).getPath();
                    auto t=(*i).getTitle();
                    emit(ctx,1,t.c_str(),p.data(),p.size());
                }
            }else if(book.hasFulltextIndex()){
                zim::Searcher searcher(book);
                auto search=searcher.search(zim::Query(path));
                auto matches=search.getResults(0,20);
                for(auto i=matches.begin();i!=matches.end();++i) {
                    auto p=i.getPath(); auto t=i.getTitle();
                    emit(ctx,1,t.c_str(),p.data(),p.size());
                }
            }
        }else{
            auto e=*path?book.getEntryByPath(path):book.getMainEntry();
            for(int i=0;e.isRedirect()&&i<10;++i)e=e.getRedirectEntry();
            auto p=e.getPath();
            if(p!=path) {emit(ctx,2,"",p.data(),p.size());return 0;}
            auto item=e.getItem();
            if(item.getSize()>64*1024*1024)return 2;
            auto mime=item.getMimetype(); auto blob=item.getData();
            emit(ctx,3,mime.c_str(),blob.data(),blob.size());
        }
        return 0;
    }catch(const std::exception& e){std::fprintf(stderr,"Archive reader: %s\n",e.what());return 1;}catch(...){return 1;}
}
